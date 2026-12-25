//! Motor local: un contenedor aislado por stage (PLANO.md, sección 4).

mod process;
mod resources;
mod source;
mod stage;

use std::process::Stdio;

use vali_core::plan::ExecutionPlan;
use vali_core::ports::{EngineError, EventSink, ExecutionEngine, RunContext, RunEvent, RunReport};
use vali_core::scheduler::run_stages;

pub use resources::{Removed, clean_leftovers, lock_for_cleaning};

use process::{Watch, checked, output};
use resources::{RunResources, cache_volume, docker, fnv1a, lock_for_run};
use stage::StageRunner;

const BASE_DOCKERFILE: &str = include_str!("base.Dockerfile");

pub struct DockerEngine;

impl ExecutionEngine for DockerEngine {
    fn run(&self, plan: &ExecutionPlan, context: &RunContext, on_event: &EventSink) -> Result<RunReport, EngineError> {
        check_daemon()?;
        let watch = Watch { cancel: &context.cancel, deadline: None };
        let image = base_image(watch, on_event)?;

        let _alive = lock_for_run()?;
        let resources = RunResources::new();
        on_event(RunEvent::Preparing("Copiando el commit".into()));
        let source = source::load(&context.repo, &image, &resources, watch)?;
        source.warnings.iter().for_each(|w| on_event(RunEvent::Warning(w.clone())));
        let artifacts = resources.name("run", "artifacts");
        resources.create_volume(&artifacts)?;
        let cache = cache_volume(&source.repo_key)?;

        let runner = StageRunner {
            resources: &resources,
            source: &source,
            base_image: &image,
            artifacts: &artifacts,
            cache: &cache,
            cancel: &context.cancel,
            on_event,
        };
        let report = run_stages(plan, context.jobs, &context.cancel, |stage| runner.run(stage));
        if let Err(e) = resources.clean() {
            on_event(RunEvent::Warning(format!("quedaron restos, usa `vali-pipeline clean`: {e}")));
        }
        Ok(report)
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
