//! `vali-pipeline`: capa de presentación. Traduce argumentos, muestra resultados y decide el código de salida.

mod deploy;
mod detect;
mod doctor;
mod events;
mod generate;
mod history;
mod infra;
mod init;
mod pr;
mod protection;
mod reporter;
mod run;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use vali_core::ports::EngineError;
use vali_core::spec::{Event, PipelineSpec};
use vali_core::validate::{has_errors, validate};
use vali_execution_docker::{clean_leftovers, lock_for_cleaning};

const SPEC_PATH: &str = ".vali-pipeline/spec.json";

/// Códigos de salida (PLANO.md, sección 10).
#[derive(Debug, Clone, Copy)]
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
    /// Mira el repo y escribe un spec con las comprobaciones que tienen sentido
    Init {
        /// Acepta todas las propuestas sin preguntar
        #[arg(long)]
        yes: bool,
        /// Rehace un spec existente
        #[arg(long)]
        force: bool,
        /// Ejecuta una vez y ofrece dejar solo informando lo que ya falla
        #[arg(long)]
        probe: bool,
    },
    /// Plantillas de comprobaciones
    Templates {
        #[command(subcommand)]
        action: TemplateAction,
    },
    /// Comprueba el spec sin ejecutar nada
    Validate,
    /// Ejecuta el commit actual con Docker
    Run(RunArgs),
    /// Ejecuta el pipeline de push y despliega en un ambiente
    Deploy(DeployArgs),
    /// Vuelve a la revisión anterior de un ambiente, sin reconstruir
    Rollback(DeployArgs),
    /// Escribe el pipeline de GitHub o GitLab y sus scripts
    Generate {
        /// Añade ese proveedor; sin indicarlo se rehacen los que ya hay (GitHub si no hay ninguno)
        #[arg(long, value_enum)]
        provider: Option<generate::Provider>,
        /// Solo comprueba que estén al día
        #[arg(long)]
        check: bool,
    },
    /// Escribe el Terraform inicial de los ambientes de AWS, si el repo no tiene
    Infra {
        /// Puerto de la aplicación; por defecto, el EXPOSE del Dockerfile
        #[arg(long)]
        port: Option<u16>,
        /// Ruta que responde 200 cuando la aplicación está bien
        #[arg(long, default_value = "/")]
        health_path: String,
        /// Dirección que podrá abrir el balanceador, como 203.0.113.7/32
        #[arg(long)]
        allow_cidr: Option<String>,
    },
    /// Comprueba que la máquina y el repo estén listos
    Doctor,
    /// Corridas anteriores, de la más reciente a la más antigua
    History {
        /// Solo las que no terminaron bien
        #[arg(long)]
        failed: bool,
        #[arg(long, default_value_t = 20)]
        limit: i64,
    },
    /// La salida de una corrida
    Logs {
        run: i32,
        #[arg(long)]
        stage: Option<String>,
    },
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

#[derive(Subcommand)]
enum TemplateAction {
    /// Cuáles hay y cuáles aplican a este repo
    List,
    /// Añade una al spec
    Add { name: String },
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
    /// Prueba también los cambios sin commit y los archivos nuevos
    #[arg(long, conflicts_with = "pr")]
    dirty: bool,
    /// Empieza en este stage
    #[arg(long, conflicts_with = "pr")]
    from: Option<String>,
    /// Prueba la cabeza de este PR y publica el resultado como estado del commit
    #[arg(long, conflicts_with = "event")]
    pr: Option<u64>,
    /// Permite ejecutar un PR de un fork, si el spec también lo permite. Revisa antes su código
    #[arg(long, requires = "pr")]
    allow_fork: bool,
    /// Cancela cuando se cierra la entrada estándar; lo usa la aplicación de escritorio
    #[arg(long, hide = true)]
    cancel_on_stdin: bool,
    /// Escribe la corrida como un JSON por línea; lo usa la aplicación de escritorio
    #[arg(long, hide = true)]
    events: bool,
}

#[derive(Args)]
struct DeployArgs {
    #[arg(long)]
    environment: String,
    /// Escribe la corrida como un JSON por línea; lo usa la aplicación de escritorio
    #[arg(long, hide = true)]
    events: bool,
    /// Cancela cuando se cierra la entrada estándar; lo usa la aplicación de escritorio
    #[arg(long, hide = true)]
    cancel_on_stdin: bool,
    /// Confirma un ambiente protegido escribiendo su nombre
    #[arg(long)]
    confirm: Option<String>,
    /// Despliega aunque el repo no tenga el CI en modo local
    #[arg(long)]
    force_local: bool,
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
        Command::Init { yes, force, probe } => {
            init::init(&cli.location, &init::Options { yes: *yes, force: *force, probe: *probe })
        }
        Command::Templates { action: TemplateAction::List } => init::list(&cli.location.repo),
        Command::Templates { action: TemplateAction::Add { name } } => init::add(&cli.location, name),
        Command::Validate => load_spec(&cli.location.spec_path()).map(|_| {
            println!("El spec es válido.");
            Exit::Success
        }),
        Command::Run(args) => run::run(&cli.location, args),
        Command::Deploy(args) => deploy::run(&cli.location, args, deploy::Kind::Deploy),
        Command::Rollback(args) => deploy::run(&cli.location, args, deploy::Kind::Rollback),
        Command::Generate { check, provider } => load_spec(&cli.location.spec_path())
            .and_then(|spec| generate::run(&cli.location.repo, &spec, *check, *provider)),
        Command::Infra { port, health_path, allow_cidr } => load_spec(&cli.location.spec_path()).and_then(|spec| {
            let request = infra::Request { port: *port, health_path, allow_cidr: allow_cidr.as_deref() };
            infra::run(&cli.location.repo, &spec, &request)
        }),
        Command::Doctor => Ok(doctor::run(&cli.location.repo, &cli.location.spec_path())),
        Command::History { failed, limit } => history::list(&cli.location.repo, *failed, *limit),
        Command::Logs { run, stage } => history::logs(&cli.location.repo, *run, stage.as_deref()),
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

fn clean(cache: bool, force: bool) -> Result<Exit, Exit> {
    let lock = lock_for_cleaning().map_err(engine_exit)?;
    if lock.is_none() && !force {
        eprintln!("Hay una corrida en curso. Usa --force para cortarla.");
        return Ok(Exit::Refused);
    }
    let removed = clean_leftovers(cache).map_err(engine_exit)?;
    println!("Borrados: {} contenedores y {} volúmenes.", removed.containers, removed.volumes);
    Ok(Exit::Success)
}

fn engine_exit(error: EngineError) -> Exit {
    eprintln!("{error}");
    match error {
        EngineError::Environment(_) => Exit::NotReady,
        EngineError::Cancelled => Exit::Cancelled,
    }
}
