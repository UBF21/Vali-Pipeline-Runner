//! `vali-pipeline`: capa de presentación. Traduce argumentos, muestra resultados y decide el código de salida.

mod doctor;
mod reporter;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::{Args, Parser, Subcommand, ValueEnum};
use vali_core::plan::compile;
use vali_core::ports::{EngineError, ExecutionEngine, RunContext};
use vali_core::spec::{Event, PipelineSpec};
use vali_core::validate::{has_errors, validate};
use vali_execution_docker::{DockerEngine, clean_leftovers, lock_for_cleaning};

use reporter::Reporter;

const SPEC_PATH: &str = ".vali-pipeline/spec.json";

/// Códigos de salida (PLANO.md, sección 10).
pub enum Exit {
    Success = 0,
    PipelineFailed = 1,
    InvalidSpec = 2,
    NotReady = 3,
    Refused = 4,
    Cancelled = 130,
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> Self {
        Self::from(exit as u8)
    }
}

#[derive(Parser)]
#[command(name = "vali-pipeline", version, about = "El mismo pipeline en tu máquina y en la nube")]
struct Cli {
    #[command(flatten)]
    location: Location,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Location {
    /// Carpeta del repo
    #[arg(long, global = true, default_value = ".")]
    repo: PathBuf,
    /// Archivo del spec; por defecto, .vali-pipeline/spec.json dentro del repo
    #[arg(long, global = true)]
    spec: Option<PathBuf>,
}

impl Location {
    fn spec_path(&self) -> PathBuf {
        self.spec.clone().unwrap_or_else(|| self.repo.join(SPEC_PATH))
    }
}

#[derive(Subcommand)]
enum Command {
    /// Comprueba el spec sin ejecutar nada
    Validate,
    /// Ejecuta el commit actual con Docker
    Run(RunArgs),
    /// Comprueba que la máquina y el repo estén listos
    Doctor,
    /// Borra restos de corridas interrumpidas
    Clean {
        /// Borra también las cachés de herramientas y dependencias
        #[arg(long)]
        cache: bool,
        /// Continúa aunque haya corridas en curso, que se cortarán
        #[arg(long)]
        force: bool,
    },
}

#[derive(Args)]
struct RunArgs {
    /// Evento que se simula
    #[arg(long, value_enum, default_value_t = EventArg::PullRequest)]
    event: EventArg,
    /// Stages a la vez
    #[arg(long, default_value_t = 2)]
    jobs: usize,
    /// Muestra toda la salida en vivo
    #[arg(long)]
    verbose: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum EventArg {
    PullRequest,
    Push,
    Manual,
}

impl From<EventArg> for Event {
    fn from(event: EventArg) -> Self {
        match event {
            EventArg::PullRequest => Self::PullRequest,
            EventArg::Push => Self::Push,
            EventArg::Manual => Self::Manual,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let exit = match &cli.command {
        Command::Validate => load_spec(&cli.location.spec_path()).map(|_| {
            println!("El spec es válido.");
            Exit::Success
        }),
        Command::Run(args) => run(&cli.location, args),
        Command::Doctor => Ok(doctor::run(&cli.location.repo, &cli.location.spec_path())),
        Command::Clean { cache, force } => clean(*cache, *force),
    };
    exit.unwrap_or_else(|exit| exit).into()
}

/// Lee y valida. Los errores ya quedan impresos.
fn load_spec(path: &Path) -> Result<PipelineSpec, Exit> {
    let invalid = |message: String| {
        eprintln!("{}: {message}", path.display());
        Exit::InvalidSpec
    };
    let text = std::fs::read_to_string(path).map_err(|e| invalid(format!("no se pudo leer el spec: {e}")))?;
    let spec = PipelineSpec::from_json(&text).map_err(|e| invalid(e.to_string()))?;
    let findings = validate(&spec);
    findings.iter().for_each(|f| eprintln!("{f}"));
    if has_errors(&findings) { Err(Exit::InvalidSpec) } else { Ok(spec) }
}

fn run(location: &Location, args: &RunArgs) -> Result<Exit, Exit> {
    let spec = load_spec(&location.spec_path())?;
    let plan = compile(&spec, args.event.into()).map_err(|e| {
        eprintln!("{e}");
        Exit::InvalidSpec
    })?;
    warn_uncommitted_spec(location);
    let context = RunContext { repo: location.repo.clone(), jobs: args.jobs, cancel: cancel_on_ctrl_c()? };
    let reporter = Reporter::new(args.verbose);
    let report = DockerEngine.run(&plan, &context, &|event| reporter.show(event)).map_err(engine_exit)?;
    reporter.summary(&report, &plan.omitted);
    Ok(match (report.cancelled(), report.succeeded()) {
        (true, _) => Exit::Cancelled,
        (false, true) => Exit::Success,
        (false, false) => Exit::PipelineFailed,
    })
}

/// El código sale del commit, pero el spec se lee de la carpeta: se avisa si no coinciden.
fn warn_uncommitted_spec(location: &Location) {
    let Ok(spec) = std::path::absolute(location.spec_path()) else { return };
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(&location.repo)
        .args(["status", "--porcelain", "--"])
        .arg(spec)
        .output();
    if status.is_ok_and(|s| s.status.success() && !s.stdout.is_empty()) {
        println!("! el spec tiene cambios sin commit y se usa tal como está en la carpeta");
    }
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

fn clean(cache: bool, force: bool) -> Result<Exit, Exit> {
    let lock = lock_for_cleaning().map_err(engine_exit)?;
    if lock.is_none() && !force {
        eprintln!("Hay una corrida en curso. Usa --force para cortarla.");
        return Ok(Exit::Refused);
    }
    let removed = clean_leftovers(cache).map_err(engine_exit)?;
    println!(
        "Borrados: {} contenedores, {} volúmenes, {} imágenes.",
        removed.containers, removed.volumes, removed.images
    );
    Ok(Exit::Success)
}

fn engine_exit(error: EngineError) -> Exit {
    eprintln!("{error}");
    match error {
        EngineError::Environment(_) => Exit::NotReady,
        EngineError::Cancelled => Exit::Cancelled,
    }
}
