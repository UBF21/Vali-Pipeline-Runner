//! Un stage como job. Lo nativo se limita a instalar herramientas, levantar servicios y mover artefactos.

use vali_core::plan::{PlannedStage, PlannedStep};
use vali_core::spec::{Event, History, Mode, PipelineSpec};
use vali_dialect_common::yaml::{Yaml, quote};
use vali_dialect_common::{Job, shell_quote as shell, step_path};

/// Lo que trae la imagen base del motor local (`base.Dockerfile`).
const BASE_IMAGE: &str = "ubuntu:24.04";
const BASE_PACKAGES: &str = "ca-certificates curl git jq libatomic1 libicu74 openssh-client tzdata unzip xz-utils zip";
const DOCKER_PACKAGES: &str = "docker.io docker-buildx docker-compose-v2";
const MISE_VERSION: &str = "v2026.12.16";
const ARTIFACTS: &str = ".vali-artifacts";

pub(crate) fn write(yaml: &mut Yaml, spec: &PipelineSpec, job: &Job, jobs: &[Job], variable: &str) {
    let stage = &job.stage;
    yaml.line(0, "");
    yaml.line(0, &format!("{}:", stage.name));
    rules(yaml, spec, &job.events, variable);
    needs(yaml, stage, jobs);
    image(yaml, stage);
    services(yaml, stage);
    variables(yaml, stage);
    yaml.line(1, &format!("timeout: {} minutes", stage.timeout.as_secs().div_ceil(60).max(1)));
    yaml.line(1, "script:");
    // Un solo bloque: así `exit` y el estado entre pasos son del job entero
    yaml.line(2, "- |");
    script(stage).lines().for_each(|line| yaml.line(3, line));
    artifacts(yaml, stage);
}

fn rules(yaml: &mut Yaml, spec: &PipelineSpec, events: &[Event], variable: &str) {
    yaml.line(1, "rules:");
    yaml.line(2, &format!("- if: {}", quote(&format!("${variable} == \"local\""))));
    yaml.line(3, "when: never");
    for event in events {
        yaml.line(2, &format!("- if: {}", quote(&condition(spec, *event))));
    }
}

fn condition(spec: &PipelineSpec, event: Event) -> String {
    let (source, branch) = match event {
        Event::PullRequest => ("merge_request_event", "CI_MERGE_REQUEST_TARGET_BRANCH_NAME"),
        Event::Push => ("push", "CI_COMMIT_BRANCH"),
        // A mano no se filtra por rama, como en GitHub
        Event::Manual => return "$CI_PIPELINE_SOURCE == \"web\"".into(),
    };
    let base = format!("$CI_PIPELINE_SOURCE == \"{source}\"");
    let branches: Vec<String> = spec
        .triggers
        .iter()
        .filter(|t| t.event == event)
        .flat_map(|t| &t.branches)
        .map(|b| format!("${branch} == \"{b}\""))
        .collect();
    if branches.is_empty() {
        return base;
    }
    format!("{base} && ({})", branches.join(" || "))
}

/// Las dependencias y, además, quien produce lo que se consume aunque no sea directa.
fn needs(yaml: &mut Yaml, stage: &PlannedStage, jobs: &[Job]) {
    let produces = |job: &Job| job.stage.produces.iter().any(|a| stage.consumes.iter().any(|c| c.name == a.name));
    let needed: Vec<(&str, bool)> = jobs
        .iter()
        .map(|job| (job, produces(job)))
        .filter(|(job, produces)| *produces || stage.depends_on.contains(&job.stage.name))
        .map(|(job, produces)| (job.stage.name.as_str(), produces))
        .collect();
    if needed.is_empty() {
        yaml.line(1, "needs: []");
        return;
    }
    yaml.line(1, "needs:");
    for (name, artifacts) in needed {
        yaml.line(2, &format!("- job: {}", quote(name)));
        yaml.line(3, &format!("artifacts: {artifacts}"));
    }
}

fn image(yaml: &mut Yaml, stage: &PlannedStage) {
    let Some(image) = &stage.image else {
        yaml.line(1, &format!("image: {BASE_IMAGE}"));
        return;
    };
    yaml.line(1, "image:");
    yaml.line(2, &format!("name: {}", quote(image)));
    yaml.line(2, "entrypoint: ['']");
    // El motor local corre como root, sea cual sea el usuario de la imagen
    yaml.line(2, "docker:");
    yaml.line(3, "user: '0'");
}

fn services(yaml: &mut Yaml, stage: &PlannedStage) {
    if stage.services.is_empty() && !stage.docker {
        return;
    }
    yaml.line(1, "services:");
    if stage.services.iter().any(|s| s.ready.is_some()) {
        // GitLab no puede ejecutar nada dentro de un servicio
        yaml.line(2, "# `ready` no se ejecuta aquí: GitLab solo espera a que el puerto responda");
    }
    if stage.docker {
        yaml.line(2, "- name: docker:29-dind");
        yaml.line(3, "alias: docker");
    }
    for service in &stage.services {
        yaml.line(2, &format!("- name: {}", quote(&service.image)));
        yaml.line(3, &format!("alias: {}", quote(&service.name)));
        if !service.env.is_empty() {
            yaml.line(3, "variables:");
            // `$$` es un `$` literal para GitLab
            service.env.iter().for_each(|(k, v)| yaml.line(4, &format!("{k}: {}", quote(&v.replace('$', "$$")))));
        }
    }
}

fn variables(yaml: &mut Yaml, stage: &PlannedStage) {
    // Sin esto GitLab clona con más historia que el motor local
    let depth = if stage.history == History::Full { "GIT_DEPTH: '0'" } else { "GIT_DEPTH: '1'" };
    yaml.line(1, "variables:");
    yaml.line(2, depth);
    if stage.docker {
        yaml.line(2, "DOCKER_HOST: tcp://docker:2375");
        yaml.line(2, "DOCKER_TLS_CERTDIR: ''");
    }
}

fn script(stage: &PlannedStage) -> String {
    let mut lines = setup(stage);
    if !stage.fail_fast {
        lines.push("vali_failed=0".into());
    }
    if stage.mode == Mode::Report {
        lines.push("vali_found=".into());
    }
    lines.extend(stage.steps.iter().enumerate().map(|(index, step)| run_step(stage, index, step)));
    for artifact in &stage.produces {
        // Aunque un paso haya fallado sin `failFast`, el job termina en error y esto no se publica
        lines.push(format!(
            "mkdir -p {ARTIFACTS} && tar -cf {ARTIFACTS}/{}.tar -- {}",
            artifact.name,
            shell(&artifact.path)
        ));
    }
    if !stage.fail_fast {
        lines.push("exit \"$vali_failed\"".into());
    }
    lines.join("\n")
}

fn setup(stage: &PlannedStage) -> Vec<String> {
    let mut lines = vec![
        "set -e".into(),
        "export VALI_SHA=\"$CI_COMMIT_SHA\"".into(),
        "export VALI_SHORT_SHA=\"$(printf %s \"$CI_COMMIT_SHA\" | cut -c1-7)\"".into(),
    ];
    if stage.image.is_none() {
        lines.extend(install(stage));
    } else {
        // Como root sobre una copia de otro usuario, git se niega
        lines.push("git config --global --add safe.directory \"$CI_PROJECT_DIR\" 2>/dev/null || true".into());
    }
    for artifact in &stage.consumes {
        lines.push(format!("rm -rf -- {}", shell(&artifact.path)));
        lines.push(format!("tar -xf {ARTIFACTS}/{}.tar", artifact.name));
    }
    if !stage.consumes.is_empty() {
        // En local no hay archivos ajenos dentro del código
        lines.push(format!("rm -rf {ARTIFACTS}"));
    }
    lines
}

/// En la imagen base: paquetes del motor local y las herramientas del spec con `mise`.
fn install(stage: &PlannedStage) -> Vec<String> {
    let docker = if stage.docker { format!(" {DOCKER_PACKAGES}") } else { String::new() };
    let mut lines = vec![format!(
        "apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
         {BASE_PACKAGES}{docker} >/dev/null"
    )];
    lines.push("git config --global --add safe.directory \"$CI_PROJECT_DIR\"".into());
    if stage.tools.is_empty() {
        return lines;
    }
    let tools: Vec<String> = stage.tools.iter().map(|(name, version)| shell(&format!("{name}@{version}"))).collect();
    lines.extend([
        "curl -fsSL https://mise.run -o /tmp/mise.sh".into(),
        format!("MISE_VERSION={MISE_VERSION} MISE_INSTALL_PATH=/usr/local/bin/mise sh /tmp/mise.sh"),
        "export MISE_IGNORED_CONFIG_PATHS=\"$CI_PROJECT_DIR\" MISE_YES=1".into(),
        "export PATH=\"$HOME/.local/share/mise/shims:$PATH\"".into(),
        format!("mise use -g -- {}", tools.join(" ")),
    ]);
    lines
}

/// Cada paso en su subshell, como en local: ni su carpeta ni sus variables pasan al siguiente.
fn run_step(stage: &PlannedStage, index: usize, step: &PlannedStep) -> String {
    let script = format!("\"$CI_PROJECT_DIR/{}\"", step_path(stage, index));
    let mut lines = vec![
        format!("echo {}", shell(&format!("── {}", step.label.replace('\n', " ")))),
        // Fuera del perdón de `report`: si falta, la comprobación no llega a hacerse
        format!("test -f {script}"),
    ];
    let directory = step.working_directory.as_deref().map(shell);
    lines.extend(directory.as_ref().map(|d| format!("test -d {d}")));
    let cd = directory.map(|d| format!("cd {d} && ")).unwrap_or_default();
    // `env` admite los mismos nombres que `docker exec -e`; una asignación de `sh`, no
    let env: String = step.env.iter().map(|(k, v)| format!(" {}", shell(&format!("{k}={v}")))).collect();
    let env = if env.is_empty() { env } else { format!("env{env} ") };
    let command = format!("({cd}{env}sh -e {script})");
    lines.push(match (stage.mode, stage.fail_fast) {
        (Mode::Report, true) => format!("{command} || {{ code=$?; {}; vali_found=1; }}", findings()),
        (Mode::Report, false) => format!("{command} || {{ code=$?; {}; }}", findings()),
        (_, false) => format!("{command} || vali_failed=1"),
        (_, true) => command,
    });
    let body = lines.join("\n");
    // Tras un hallazgo no se ejecutan más pasos, pero sí se guardan los artefactos
    if stage.mode == Mode::Report && stage.fail_fast {
        return format!("if [ -z \"$vali_found\" ]; then\n{body}\nfi");
    }
    body
}

/// Igual que el motor: desde 125 la comprobación no llegó a hacerse y sí detiene.
fn findings() -> &'static str {
    "[ \"$code\" -lt 125 ] || exit \"$code\"; echo 'Hallazgos (solo informa)'"
}

fn artifacts(yaml: &mut Yaml, stage: &PlannedStage) {
    if stage.produces.is_empty() {
        return;
    }
    yaml.line(1, "artifacts:");
    yaml.line(2, "paths:");
    stage.produces.iter().for_each(|a| yaml.line(3, &format!("- {}", quote(&format!("{ARTIFACTS}/{}.tar", a.name)))));
}
