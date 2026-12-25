//! Escribe el plan como un workflow de GitHub Actions que ejecuta los mismos scripts que el motor local (ADR 0001).

mod job;
mod repo;
mod scripts;
mod yaml;

use vali_core::plan::{ExecutionPlan, Omitted, PlanError, PlannedStage, compile};
use vali_core::ports::{DialectError, PipelineDialect, Rendered, RenderedFile};
use vali_core::spec::{Event, PipelineSpec};

pub use repo::GhCli;
use yaml::{Yaml, quote};

const WORKFLOW: &str = ".github/workflows/vali-pipeline.yml";
pub const GENERATED_DIR: &str = ".vali-pipeline/generated";
pub const HEADER: &str =
    "# Generado por vali-pipeline; no editar. Cambia spec.json y ejecuta `vali-pipeline generate`.";
const GATE: &str = "ci-ok";

pub struct GithubActions;

/// Un stage y los eventos en los que corre.
struct Job {
    stage: PlannedStage,
    events: Vec<Event>,
}

impl PipelineDialect for GithubActions {
    fn render(&self, spec: &PipelineSpec) -> Result<Rendered, DialectError> {
        let (jobs, omitted) = collect(spec)?;
        jobs.iter().try_for_each(|job| check(&job.stage))?;
        let mut files = vec![
            RenderedFile { path: WORKFLOW.into(), content: workflow(spec, &jobs)? },
            // Con CRLF, `sh` no puede ejecutar los scripts
            RenderedFile {
                path: format!("{GENERATED_DIR}/.gitattributes"),
                content: format!("{HEADER}\n*.sh text eol=lf\n"),
            },
        ];
        files.extend(jobs.iter().flat_map(|job| scripts::files(&job.stage)));
        Ok(Rendered { files, omitted })
    }
}

fn collect(spec: &PipelineSpec) -> Result<(Vec<Job>, Vec<Omitted>), DialectError> {
    let mut jobs: Vec<Job> = Vec::new();
    let mut omitted: Vec<Omitted> = Vec::new();
    for trigger in &spec.triggers {
        let plan = match compile(spec, trigger.event) {
            Ok(plan) => plan,
            Err(PlanError::NothingToRun) => continue,
            Err(e) => return Err(DialectError::Plan(e)),
        };
        add(&mut jobs, &mut omitted, plan);
    }
    // En el orden del spec, sea cual sea el evento que los trajo
    jobs.sort_by_key(|job| spec.stages.iter().position(|s| s.name == job.stage.name));
    if jobs.is_empty() {
        return Err(DialectError::Plan(PlanError::NothingToRun));
    }
    Ok((jobs, omitted))
}

fn add(jobs: &mut Vec<Job>, omitted: &mut Vec<Omitted>, plan: ExecutionPlan) {
    for stage in plan.omitted {
        if !omitted.iter().any(|o| o.stage == stage.stage) {
            omitted.push(stage);
        }
    }
    for stage in plan.stages {
        match jobs.iter_mut().find(|job| job.stage.name == stage.name) {
            Some(job) => job.events.push(plan.event),
            None => jobs.push(Job { stage, events: vec![plan.event] }),
        }
    }
}

/// V16: lo que GitHub no puede expresar igual que el motor local.
fn check(stage: &PlannedStage) -> Result<(), DialectError> {
    let unsupported = |why: &str| Err(DialectError::Unsupported(format!("'{}': {why}", stage.name)));
    let starts_well = stage.name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    if !starts_well || !stage.name.chars().all(valid) || stage.name == GATE {
        return unsupported("no sirve como id de job (letras, números, '-' y '_'; `ci-ok` está reservado)");
    }
    // Con un daemon del runner, `-v "$PWD:..."` desde una imagen propia montaría una carpeta vacía
    if stage.image.is_some() && stage.docker {
        return unsupported("`image` junto con `docker: true` no se comporta igual en GitHub");
    }
    let interpreted = |value: &str| value.contains("${{") || value.contains('\n');
    if workflow_texts(stage).any(interpreted) {
        return unsupported("GitHub interpretaría un texto con `${{` o con saltos de línea");
    }
    Ok(())
}

/// Los textos del spec que acaban escritos en el workflow.
fn workflow_texts(stage: &PlannedStage) -> impl Iterator<Item = &str> {
    let steps = stage.steps.iter();
    let env = steps.clone().flat_map(|s| s.env.values());
    let directories = steps.filter_map(|s| s.working_directory.as_ref());
    let artifacts = stage.produces.iter().chain(&stage.consumes).map(|a| &a.path);
    let tools = stage.tools.iter().flat_map(|(name, version)| [name, version]);
    env.chain(directories).chain(artifacts).chain(tools).chain(&stage.image).map(String::as_str)
}

fn workflow(spec: &PipelineSpec, jobs: &[Job]) -> Result<String, DialectError> {
    let mut yaml = Yaml::default();
    yaml.line(0, HEADER);
    yaml.line(0, &format!("name: {}", quote(&format!("{} (vali-pipeline)", spec.name))));
    triggers(&mut yaml, spec)?;
    yaml.line(0, "permissions:");
    yaml.line(1, "contents: read");
    yaml.line(0, "jobs:");
    let variable = provider_variable(spec)?;
    jobs.iter().for_each(|j| job::write(&mut yaml, j, spec.triggers.len(), &variable));
    gate(&mut yaml, jobs, &variable);
    Ok(yaml.finish())
}

fn provider_variable(spec: &PipelineSpec) -> Result<String, DialectError> {
    let name = spec.policy.provider_variable.as_deref().unwrap_or("CI_PROVIDER");
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || name.is_empty() {
        return Err(DialectError::Unsupported(format!("providerVariable '{name}' no es un nombre de variable")));
    }
    Ok(name.to_owned())
}

fn triggers(yaml: &mut Yaml, spec: &PipelineSpec) -> Result<(), DialectError> {
    yaml.line(0, "on:");
    for trigger in &spec.triggers {
        if trigger.branches.iter().any(|b| b.contains('\n')) {
            return Err(DialectError::Unsupported("una rama no puede tener saltos de línea".into()));
        }
        let branches: Vec<String> = trigger.branches.iter().map(|b| quote(b)).collect();
        let name = match trigger.event {
            Event::PullRequest => "pull_request",
            Event::Push => "push",
            Event::Manual => "workflow_dispatch",
        };
        yaml.line(1, &format!("{name}:"));
        if !branches.is_empty() && trigger.event != Event::Manual {
            yaml.line(2, &format!("branches: [{}]", branches.join(", ")));
        }
    }
    Ok(())
}

/// El único check que hay que exigir en la protección de rama.
fn gate(yaml: &mut Yaml, jobs: &[Job], variable: &str) {
    let names: Vec<&str> = jobs.iter().map(|j| j.stage.name.as_str()).collect();
    yaml.line(1, &format!("{GATE}:"));
    yaml.line(2, &format!("needs: [{}]", names.join(", ")));
    yaml.line(2, &format!("if: ${{{{ always() && vars.{variable} != 'local' }}}}"));
    yaml.line(2, "runs-on: ubuntu-latest");
    yaml.line(2, "steps:");
    yaml.line(3, "- name: Todos los stages en verde");
    yaml.line(4, "if: ${{ contains(needs.*.result, 'failure') || contains(needs.*.result, 'cancelled') || !contains(needs.*.result, 'success') }}");
    yaml.line(4, "run: exit 1");
    yaml.line(3, "- run: echo correcto");
}
