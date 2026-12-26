//! Lo que comparten los dialectos: qué stages se generan, sus scripts y el emisor de YAML.

pub mod yaml;

use vali_core::plan::{ExecutionPlan, Omitted, PlanError, PlannedStage, compile};
use vali_core::ports::{DialectError, RenderedFile};
use vali_core::spec::{Event, PipelineSpec};

pub const GENERATED_DIR: &str = ".vali-pipeline/generated";
pub const HEADER: &str =
    "# Generado por vali-pipeline; no editar. Cambia spec.json y ejecuta `vali-pipeline generate`.";

/// Un stage y los eventos en los que corre.
pub struct Job {
    pub stage: PlannedStage,
    pub events: Vec<Event>,
}

/// Los stages de todos los triggers, en el orden del spec, y los que no se pueden generar.
pub fn collect(spec: &PipelineSpec) -> Result<(Vec<Job>, Vec<Omitted>), DialectError> {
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

/// Los textos del spec que acaban escritos en el archivo del proveedor.
pub fn spec_texts(stage: &PlannedStage) -> impl Iterator<Item = &str> {
    let steps = stage.steps.iter();
    let env = steps.clone().flat_map(|s| s.env.values());
    let directories = steps.filter_map(|s| s.working_directory.as_ref());
    let artifacts = stage.produces.iter().chain(&stage.consumes).map(|a| &a.path);
    let tools = stage.tools.iter().flat_map(|(name, version)| [name, version]);
    env.chain(directories).chain(artifacts).chain(tools).chain(&stage.image).map(String::as_str)
}

/// El nombre de un stage como id de job.
pub fn is_job_id(name: &str) -> bool {
    let starts_well = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    starts_well && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// La variable del interruptor, comprobada porque se escribe dentro de una expresión.
pub fn provider_variable(spec: &PipelineSpec) -> Result<String, DialectError> {
    let name = spec.policy.provider_variable.as_deref().unwrap_or("CI_PROVIDER");
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || name.is_empty() {
        return Err(DialectError::Unsupported(format!("providerVariable '{name}' no es un nombre de variable")));
    }
    Ok(name.to_owned())
}

pub fn step_path(stage: &PlannedStage, index: usize) -> String {
    format!("{GENERATED_DIR}/{}/{:02}.sh", stage.name, index + 1)
}

pub fn step_files(stage: &PlannedStage) -> impl Iterator<Item = RenderedFile> {
    stage.steps.iter().enumerate().map(|(index, step)| RenderedFile {
        path: step_path(stage, index),
        content: format!("{HEADER}\n{}\n", step.script),
    })
}

/// Con CRLF, `sh` no puede ejecutar los scripts.
pub fn attributes() -> RenderedFile {
    RenderedFile { path: format!("{GENERATED_DIR}/.gitattributes"), content: format!("{HEADER}\n*.sh text eol=lf\n") }
}

/// Comillas simples de POSIX.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}
