//! Motor local: un contenedor aislado por stage (PLANO.md, sección 4).

mod daemon;
mod process;
mod resources;
mod source;
mod stage;

use std::process::Stdio;

use vali_core::plan::ExecutionPlan;
use vali_core::ports::{EngineError, EventSink, ExecutionEngine, RunContext, RunEvent, RunReport, Sensitive};
use vali_core::scheduler::run_stages;

pub use resources::{Removed, clean_leftovers, lock_for_cleaning};

use process::{Watch, checked, output};
use resources::{RunResources, docker, fnv1a, lock_for_run};
use stage::StageRunner;

const BASE_DOCKERFILE: &str = include_str!("base.Dockerfile");

pub struct DockerEngine;

impl ExecutionEngine for DockerEngine {
    fn run(&self, plan: &ExecutionPlan, context: &RunContext, on_event: &EventSink) -> Result<RunReport, EngineError> {
        check_daemon()?;
        // Nada sale del motor sin pasar por aquí
        let on_event = |event| on_event(redacted(&context.sensitive, event));
        let on_event: &EventSink = &on_event;
        let watch = Watch { cancel: &context.cancel, deadline: None };
        let image = base_image(watch, on_event)?;

        let _alive = lock_for_run()?;
        let resources = RunResources::new();
        on_event(RunEvent::Preparing("Copiando el commit".into()));
        let source = source::load(&context.repo, context.dirty, &image, &resources, watch)?;
        if context.commit.as_ref().is_some_and(|commit| *commit != source.sha) {
            return Err(EngineError::Environment("HEAD cambió antes de copiar el commit".into()));
        }
        source.warnings.iter().for_each(|w| on_event(RunEvent::Warning(w.clone())));
        for artifact in plan.stages.iter().flat_map(|s| &s.produces) {
            resources.create_volume(&resources.name("art", &artifact.name))?;
        }

        let runner = StageRunner {
            resources: &resources,
            source: &source,
            base_image: &image,
            event: plan.event,
            cancel: &context.cancel,
            sensitive: &context.sensitive,
            variables: plan.deployment.as_ref().map(|d| &d.variables),
            on_event,
        };
        let report = run_stages(plan, context.jobs, &context.cancel, |stage| runner.run(stage));
        if let Err(e) = resources.clean() {
            on_event(RunEvent::Warning(format!("quedaron restos, usa `vali-pipeline clean`: {e}")));
        }
        Ok(report)
    }
}

fn redacted(sensitive: &Sensitive, event: RunEvent) -> RunEvent {
    match event {
        RunEvent::Output { stage, line } => RunEvent::Output { stage, line: sensitive.redact(&line) },
        RunEvent::StageProblem { stage, message } => {
            RunEvent::StageProblem { stage, message: sensitive.redact(&message) }
        }
        RunEvent::Warning(message) => RunEvent::Warning(sensitive.redact(&message)),
        other => other,
    }
}

/// Versión del daemon, si responde y ejecuta contenedores Linux.
pub fn check_daemon() -> Result<String, EngineError> {
    let info = output(docker(&["version", "--format", "{{.Server.Os}} {{.Server.Version}}"]))
        .map_err(|e| EngineError::Environment(format!("Docker no responde. Abre Docker Desktop y reintenta. ({e})")))?;
    match info.split_once(' ') {
        Some(("linux", version)) => Ok(version.to_owned()),
        _ => Err(EngineError::Environment("Docker está en modo contenedores Windows; cámbialo a Linux".into())),
    }
}

/// La construye una vez por versión del Dockerfile incluido en el binario.
fn base_image(watch: Watch, on_event: &EventSink) -> Result<String, EngineError> {
    let tag = format!("vali-pipeline-base:{:016x}", fnv1a(BASE_DOCKERFILE.as_bytes()));
    if output(docker(&["image", "inspect", "--format", "ok", &tag])).is_ok() {
        return Ok(tag);
    }
    on_event(RunEvent::Preparing("Construyendo la imagen base (solo la primera vez)".into()));
    let mut build = docker(&["build", "-q", "-t", &tag, "-"]);
    build.stdin(dockerfile_as_stdin()?);
    checked("la imagen base", build, watch)?;
    Ok(tag)
}

fn dockerfile_as_stdin() -> Result<Stdio, EngineError> {
    use std::io::Write;
    let (reader, mut writer) =
        std::io::pipe().map_err(|e| EngineError::Environment(format!("no se pudo crear un pipe: {e}")))?;
    // Cabe en el búfer del pipe (menos de 4 KB), así que no bloquea sin lector
    writer
        .write_all(BASE_DOCKERFILE.as_bytes())
        .map_err(|e| EngineError::Environment(format!("no se pudo pasar el Dockerfile: {e}")))?;
    Ok(Stdio::from(reader))
}
