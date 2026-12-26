//! Un stage como job. Lo nativo se limita a traer el código, instalar herramientas y mover artefactos.

use vali_core::plan::{PlannedStage, PlannedStep};
use vali_core::spec::{Event, History, Mode};
use vali_dialect_common::yaml::{Yaml, quote};
use vali_dialect_common::{Job, shell_quote as shell, step_path};

use crate::scripts::{container_name, services_path};

const CONTAINER: &str = "vali-stage";
/// El motor local prueba el commit cabeza del PR, no el de la fusión simulada.
const HEAD_SHA: &str = "${{ github.event.pull_request.head.sha || github.sha }}";
const ALWAYS_AFTER_SETUP: &str = "${{ !cancelled() && steps.setup.outcome == 'success' }}";

pub(crate) fn write(yaml: &mut Yaml, job: &Job, triggers: usize, variable: &str) {
    header(yaml, job, triggers, variable);
    checkout(yaml, &job.stage);
    setup(yaml, &job.stage);
    job.stage.steps.iter().enumerate().for_each(|(index, step)| run_step(yaml, &job.stage, index, step));
    after_steps(yaml, &job.stage);
}

fn header(yaml: &mut Yaml, job: &Job, triggers: usize, variable: &str) {
    let stage = &job.stage;
    yaml.line(1, &format!("{}:", stage.name));
    if !stage.depends_on.is_empty() {
        yaml.line(2, &format!("needs: [{}]", stage.depends_on.join(", ")));
    }
    yaml.line(2, &format!("if: ${{{{ {} }}}}", condition(&job.events, triggers, variable)));
    yaml.line(2, "runs-on: ubuntu-latest");
    yaml.line(2, &format!("timeout-minutes: {}", stage.timeout.as_secs().div_ceil(60).max(1)));
    yaml.line(2, "steps:");
}

fn condition(events: &[Event], triggers: usize, variable: &str) -> String {
    let base = format!("vars.{variable} != 'local'");
    let names: Vec<&str> = events.iter().map(|e| event_name(*e)).collect();
    let limited = names.iter().map(|n| format!("github.event_name == '{n}'")).collect::<Vec<_>>().join(" || ");
    if events.len() == triggers {
        return base;
    }
    format!("{base} && ({limited})")
}

fn event_name(event: Event) -> &'static str {
    match event {
        Event::PullRequest => "pull_request",
        Event::Push => "push",
        Event::Manual => "workflow_dispatch",
    }
}

fn checkout(yaml: &mut Yaml, stage: &PlannedStage) {
    yaml.line(3, "- uses: actions/checkout@v4");
    yaml.line(4, "with:");
    yaml.line(5, &format!("ref: {HEAD_SHA}"));
    // El checkout local no tiene credenciales
    yaml.line(5, "persist-credentials: false");
    if stage.history == History::Full {
        yaml.line(5, "fetch-depth: 0");
    }
}

fn setup(yaml: &mut Yaml, stage: &PlannedStage) {
    if !stage.tools.is_empty() {
        yaml.line(3, "- uses: jdx/mise-action@v2");
        yaml.line(4, "with:");
        yaml.line(5, "install: false");
    }
    for artifact in &stage.consumes {
        yaml.line(3, "- uses: actions/download-artifact@v4");
        yaml.line(4, "with:");
        yaml.line(5, &format!("name: {}", artifact.name));
        yaml.line(5, "path: ${{ runner.temp }}/vali-artifacts");
        let restore = format!(
            "rm -rf -- {}\ntar -xf \"$RUNNER_TEMP/vali-artifacts/{}.tar\"",
            shell(&artifact.path),
            artifact.name
        );
        yaml.line(3, "- name: Restaurar artefacto");
        yaml.block(4, "run", &restore);
    }
    yaml.line(3, "- name: Preparar");
    yaml.line(4, "id: setup");
    yaml.block(4, "run", &setup_script(stage));
}

fn setup_script(stage: &PlannedStage) -> String {
    let mut variables = vec!["VALI_SHA=$(git rev-parse HEAD)", "VALI_SHORT_SHA=$(git rev-parse HEAD | cut -c1-7)"];
    if !stage.tools.is_empty() {
        // Para todos los pasos, no solo para instalar
        variables.push("MISE_IGNORED_CONFIG_PATHS=$GITHUB_WORKSPACE");
    }
    let echoes: Vec<String> = variables.iter().map(|variable| format!("echo \"{variable}\"")).collect();
    let mut lines = vec![format!("{{ {}; }} >> \"$GITHUB_ENV\"", echoes.join("; "))];
    if !stage.tools.is_empty() {
        let tools: Vec<String> =
            stage.tools.iter().map(|(name, version)| shell(&format!("{name}@{version}"))).collect();
        lines.push(format!("MISE_IGNORED_CONFIG_PATHS=\"$GITHUB_WORKSPACE\" mise use -g -- {}", tools.join(" ")));
    }
    if !stage.services.is_empty() {
        lines.push(format!("sh -e {}", services_path(stage)));
    }
    if let Some(image) = &stage.image {
        lines.push(start_container(stage, image));
        // El contenedor es root sobre una carpeta del runner: sin esto git se niega
        lines.push(format!(
            "docker exec {CONTAINER} sh -c 'git config --global --add safe.directory /workspace || true'"
        ));
    }
    lines.join("\n")
}

/// Un contenedor para todo el stage, como en local: lo que instala un paso lo ve el siguiente.
fn start_container(stage: &PlannedStage, image: &str) -> String {
    let network = if stage.services.is_empty() { "" } else { " --network host" };
    format!(
        "docker run -d --name {CONTAINER} --user 0{network} -v \"$PWD:/workspace\" -w /workspace \
         --entrypoint sh {} -c 'while :; do sleep 3600; done'",
        shell(image)
    )
}

fn run_step(yaml: &mut Yaml, stage: &PlannedStage, index: usize, step: &PlannedStep) {
    yaml.line(3, &format!("- name: {}", quote(&step.label.replace("${{", "$ {{"))));
    if let Some(condition) = step_condition(stage, index) {
        yaml.line(4, &format!("if: {condition}"));
    }
    if !step.env.is_empty() {
        yaml.line(4, "env:");
        step.env.iter().for_each(|(k, v)| yaml.line(5, &format!("{k}: {}", quote(v))));
    }
    let command = command(stage, index, step);
    let command = if stage.mode == Mode::Report { forgive_findings(&command) } else { command };
    let mut lines = preconditions(stage, index, step);
    lines.push(command);
    yaml.block(4, "run", &lines.join("\n"));
}

fn step_condition(stage: &PlannedStage, index: usize) -> Option<&'static str> {
    match (stage.fail_fast, stage.mode) {
        (false, _) if index > 0 => Some(ALWAYS_AFTER_SETUP),
        (true, Mode::Report) if index > 0 => Some("${{ env.VALI_FOUND != '1' }}"),
        _ => None,
    }
}

fn preconditions(stage: &PlannedStage, index: usize, step: &PlannedStep) -> Vec<String> {
    let script = step_path(stage, index);
    let directory = step.working_directory.as_deref();
    let mut lines = vec![format!("test -f \"$GITHUB_WORKSPACE/{script}\"")];
    if stage.image.is_none() {
        lines.extend(directory.map(|d| format!("cd {}", shell(d))));
        return lines;
    }
    lines.push(format!("[ \"$(docker inspect -f '{{{{.State.Running}}}}' {CONTAINER})\" = true ]"));
    lines.extend(directory.map(|d| format!("docker exec {CONTAINER} test -d {}", shell(&format!("/workspace/{d}")))));
    lines
}

fn command(stage: &PlannedStage, index: usize, step: &PlannedStep) -> String {
    let script = step_path(stage, index);
    if stage.image.is_none() {
        return format!("sh -e \"$GITHUB_WORKSPACE/{script}\"");
    }
    let directory = step.working_directory.as_deref();
    let workdir = directory.map_or_else(|| "/workspace".into(), |d| format!("/workspace/{d}"));
    let env: String = ["CI", "VALI_SHA", "VALI_SHORT_SHA"]
        .into_iter()
        .chain(step.env.keys().map(String::as_str))
        .map(|name| format!(" -e {name}"))
        .collect();
    format!("docker exec{env} -w {} {CONTAINER} sh -e {}", shell(&workdir), shell(&format!("/workspace/{script}")))
}

/// Igual que el motor: desde 125 la comprobación no llegó a hacerse y sí detiene.
fn forgive_findings(command: &str) -> String {
    format!(
        "{command} || {{ code=$?; [ \"$code\" -lt 125 ] || exit \"$code\"; echo VALI_FOUND=1 >> \"$GITHUB_ENV\"; \
         echo \"::warning::Hallazgos (solo informa)\"; }}"
    )
}

fn after_steps(yaml: &mut Yaml, stage: &PlannedStage) {
    for service in &stage.services {
        yaml.line(3, &format!("- name: {}", quote(&format!("El servicio {} sigue vivo", service.name))));
        yaml.line(4, &format!("if: {ALWAYS_AFTER_SETUP}"));
        let running = format!("docker inspect -f '{{{{.State.Running}}}}' {} | grep -qx true", container_name(service));
        yaml.block(4, "run", &running);
    }
    for artifact in &stage.produces {
        let archive = format!("$RUNNER_TEMP/{}.tar", artifact.name);
        yaml.line(3, "- name: Empaquetar artefacto");
        yaml.block(4, "run", &format!("tar -cf \"{archive}\" -- {}", shell(&artifact.path)));
        yaml.line(3, "- uses: actions/upload-artifact@v4");
        yaml.line(4, "with:");
        yaml.line(5, &format!("name: {}", artifact.name));
        yaml.line(5, &format!("path: ${{{{ runner.temp }}}}/{}.tar", artifact.name));
        yaml.line(5, "if-no-files-found: error");
    }
}
