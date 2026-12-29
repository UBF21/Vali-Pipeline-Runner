//! `run`: compila, ejecuta con Docker y, con `--pr`, publica el resultado.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use vali_core::plan::{ExecutionPlan, PlanError, compile};
use vali_core::ports::{ExecutionEngine, RunContext, RunReport, Sensitive};
use vali_core::spec::{Event, PipelineSpec};
use vali_dialect_github::GhCli;
use vali_execution_docker::DockerEngine;

use crate::history::Recorder;
use crate::pr::{Check, Outcome, check_pull_request};
use crate::reporter::Reporter;
use crate::{EventArg, Exit, Location, RunArgs, engine_exit, generate, load_spec};

pub fn run(location: &Location, args: &RunArgs) -> Result<Exit, Exit> {
    let spec = load_spec(&location.spec_path())?;
    let event = if args.pr.is_some() { Event::PullRequest } else { args.event.into() };
    let invalid = |e: PlanError| {
        eprintln!("{e}");
        Exit::InvalidSpec
    };
    let mut plan = compile(&spec, event).map_err(invalid)?;
    if let Some(stage) = &args.from {
        plan.start_at(stage).map_err(invalid)?;
    }
    let Some(number) = args.pr else {
        if !spec_is_committed(location) {
            println!("! el spec tiene cambios sin commit y se usa tal como está en la carpeta");
        }
        return execute(location, &plan, Execution::of(args, &plan, None)).map(|report| exit_of(&report));
    };
    publish(location, args, &spec, &plan, number)
}

/// Una corrida de prueba para `init --probe`: el código es el del commit; el spec, el recién escrito.
pub fn probe(location: &Location, spec: &PipelineSpec) -> Result<RunReport, Exit> {
    let plan = compile(spec, Event::PullRequest).map_err(|e| {
        eprintln!("{e}");
        Exit::InvalidSpec
    })?;
    let args = RunArgs {
        event: EventArg::PullRequest,
        jobs: 2,
        verbose: false,
        pr: None,
        allow_fork: false,
        dirty: false,
        from: None,
        cancel_on_stdin: false,
        events: false,
    };
    execute(location, &plan, Execution::of(&args, &plan, None))
}

fn publish(
    location: &Location,
    args: &RunArgs,
    spec: &PipelineSpec,
    plan: &ExecutionPlan,
    number: u64,
) -> Result<Exit, Exit> {
    // El estado habla del commit: el spec que se ejecuta tiene que ser el de ese commit
    if !spec_is_committed(location) {
        eprintln!("El spec tiene cambios sin commit; no se publica un estado con él.");
        return Err(Exit::Refused);
    }
    let sha = git(&location.repo, &["rev-parse", "HEAD"]).ok_or_else(|| {
        eprintln!("no hay un commit que probar en {}", location.repo.display());
        Exit::NotReady
    })?;
    let context = spec.policy.status_context.as_deref().unwrap_or("ci-ok (local)");
    let check = Check { number, local_sha: &sha, context, allow_forks: spec.policy.allow_forks && args.allow_fork };
    let provider = GhCli { repo: location.repo.clone() };
    if !generate::is_current(&location.repo, spec) {
        eprintln!("El workflow generado no corresponde al spec: ejecuta `vali-pipeline generate` y haz commit.");
        return Err(Exit::Refused);
    }
    check_pull_request(&provider, &check, || {
        let report = execute(location, plan, Execution::of(args, plan, Some(sha.clone())))?;
        let exit = exit_of(&report);
        Ok(Outcome { exit, description: describe(exit, &sha, plan) })
    })
}

fn describe(exit: Exit, sha: &str, plan: &ExecutionPlan) -> String {
    let result = match exit {
        Exit::Success => "correcto",
        Exit::PipelineFailed => "falló",
        _ => "no terminó",
    };
    let omitted: Vec<&str> = plan.omitted.iter().map(|o| o.stage.as_str()).collect();
    let omitted = if omitted.is_empty() { String::new() } else { format!("; sin ejecutar: {}", omitted.join(", ")) };
    format!("CI local {result} ({sha:.7}){omitted}")
}

/// Cómo se ejecuta un plan y con qué nombre queda en el historial.
pub struct Execution {
    pub jobs: usize,
    pub verbose: bool,
    pub commit: Option<String>,
    pub dirty: bool,
    pub sensitive: Sensitive,
    pub label: String,
    pub cancel_on_stdin: bool,
    pub events: bool,
}

impl Execution {
    fn of(args: &RunArgs, plan: &ExecutionPlan, commit: Option<String>) -> Self {
        let changes = if args.dirty { " +cambios" } else { "" };
        let label = format!("{:?}{changes}", plan.event);
        let sensitive = Sensitive::default();
        Self {
            jobs: args.jobs,
            verbose: args.verbose,
            commit,
            dirty: args.dirty,
            sensitive,
            label,
            cancel_on_stdin: args.cancel_on_stdin,
            events: args.events,
        }
    }
}

pub fn execute(location: &Location, plan: &ExecutionPlan, execution: Execution) -> Result<RunReport, Exit> {
    let Execution { jobs, verbose, commit, dirty, sensitive, label, cancel_on_stdin, events } = execution;
    let cancel = cancel_on_ctrl_c()?;
    if cancel_on_stdin {
        let signal = cancel.clone();
        std::thread::spawn(move || cancel_at_end(std::io::stdin().lock(), &signal));
    }
    let context = RunContext { repo: location.repo.clone(), jobs, commit, dirty, cancel, sensitive };
    let reporter = Reporter::new(verbose, events);
    reporter.plan(plan);
    let recorder = Recorder::start();
    // Antes de correr: es el commit que se va a copiar
    let sha = git(&location.repo, &["rev-parse", "HEAD"]).unwrap_or_default();
    let on_event = |event| {
        recorder.observe(&event);
        reporter.show(event);
    };
    let report = DockerEngine.run(plan, &context, &on_event).map_err(engine_exit)?;
    reporter.summary(&report, &plan.omitted);
    if let Some(id) = recorder.save(plan, &location.repo, sha, &label, &report) {
        println!("Guardada como corrida #{id} (`vali-pipeline logs {id}`)");
    }
    Ok(report)
}

pub fn exit_of(report: &RunReport) -> Exit {
    match (report.cancelled(), report.succeeded()) {
        (true, _) => Exit::Cancelled,
        (false, true) => Exit::Success,
        (false, false) => Exit::PipelineFailed,
    }
}

pub fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git").arg("-C").arg(repo).args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// El spec está en git y sin cambios.
pub fn spec_is_committed(location: &Location) -> bool {
    let Ok(spec) = std::path::absolute(location.spec_path()) else { return false };
    let spec = spec.to_string_lossy();
    git(&location.repo, &["ls-files", "--error-unmatch", "--", &spec]).is_some()
        && git(&location.repo, &["status", "--porcelain", "--", &spec]).is_some_and(|changes| changes.is_empty())
}

/// Lo que llegue se ignora: la señal es que la entrada se cierre.
fn cancel_at_end(mut input: impl std::io::Read, cancel: &AtomicBool) {
    let _ = std::io::copy(&mut input, &mut std::io::sink());
    cancel.store(true, Ordering::SeqCst);
}

fn cancel_on_ctrl_c() -> Result<Arc<AtomicBool>, Exit> {
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = cancel.clone();
    let handler = move || {
        if signal.swap(true, Ordering::SeqCst) {
            eprintln!("Salida forzada. Usa `vali-pipeline clean` para borrar los restos.");
            std::process::exit(Exit::Cancelled as i32);
        }
        eprintln!("\nCancelando y limpiando... (Ctrl+C otra vez para salir ya)");
    };
    ctrlc::set_handler(handler).map_err(|e| {
        eprintln!("no se pudo preparar la cancelación con Ctrl+C: {e}");
        Exit::NotReady
    })?;
    Ok(cancel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_the_input_cancels() {
        let cancel = AtomicBool::new(false);
        cancel_at_end(&b"ignorado"[..], &cancel);
        assert!(cancel.load(Ordering::SeqCst));
    }
}
