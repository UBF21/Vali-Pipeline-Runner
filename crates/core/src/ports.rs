//! Lo que el core pide a los adaptadores y lo que recibe de ellos.

mod sensitive;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::plan::{ExecutionPlan, Omitted, PlanError};
use crate::spec::PipelineSpec;

pub use sensitive::Sensitive;

pub trait ExecutionEngine {
    fn run(&self, plan: &ExecutionPlan, context: &RunContext, on_event: &EventSink) -> Result<RunReport, EngineError>;
}

/// Recibe eventos de varios stages a la vez.
pub type EventSink<'a> = dyn Fn(RunEvent) + Sync + 'a;

#[derive(Debug, Clone)]
pub struct RunContext {
    pub repo: PathBuf,
    pub jobs: usize,
    /// Si se indica, el motor falla en lugar de probar otro commit.
    pub commit: Option<String>,
    /// Probar la carpeta como está: cambios sin commit y archivos nuevos, salvo lo ignorado por git.
    pub dirty: bool,
    pub cancel: Arc<AtomicBool>,
    pub sensitive: Sensitive,
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// Falta algo en la máquina: Docker apagado, sin commits, sin red...
    #[error("{0}")]
    Environment(String),
    #[error("corrida cancelada")]
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageStatus {
    Passed,
    /// Falló en `mode: report`: se avisa, pero no detiene nada.
    Reported,
    Failed,
    TimedOut,
    Skipped,
    Cancelled,
}

impl StageStatus {
    pub fn allows_dependents(self) -> bool {
        matches!(self, Self::Passed | Self::Reported)
    }
}

#[derive(Debug, Clone)]
pub enum RunEvent {
    Preparing(String),
    StageStarted {
        stage: String,
    },
    StepStarted {
        stage: String,
        step: String,
    },
    Output {
        stage: String,
        line: String,
    },
    StepFinished {
        stage: String,
        step: String,
        ok: bool,
        elapsed: Duration,
    },
    /// Fallo del propio stage, fuera de un paso: servicio, artefacto, herramienta...
    StageProblem {
        stage: String,
        message: String,
    },
    StageFinished {
        stage: String,
        status: StageStatus,
        elapsed: Duration,
    },
    Warning(String),
}

#[derive(Debug, Clone)]
pub struct StageReport {
    pub name: String,
    pub status: StageStatus,
    pub elapsed: Duration,
}

#[derive(Debug, Clone)]
pub struct RunReport {
    pub stages: Vec<StageReport>,
}

impl RunReport {
    pub fn succeeded(&self) -> bool {
        !self.stages.is_empty() && self.stages.iter().all(|s| s.status.allows_dependents())
    }

    pub fn cancelled(&self) -> bool {
        self.stages.iter().any(|s| s.status == StageStatus::Cancelled)
    }
}

/// Traduce el spec a los archivos nativos de un proveedor de CI.
pub trait PipelineDialect {
    fn render(&self, spec: &PipelineSpec) -> Result<Rendered, DialectError>;
}

#[derive(Debug, Clone)]
pub struct Rendered {
    pub files: Vec<RenderedFile>,
    pub omitted: Vec<Omitted>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedFile {
    /// Relativa a la raíz del repo, con `/`.
    pub path: String,
    pub content: String,
}

#[derive(Debug, thiserror::Error)]
pub enum DialectError {
    #[error(transparent)]
    Plan(PlanError),
    /// V16.
    #[error("error V16: {0}")]
    Unsupported(String),
}

/// La cuenta de la nube de un ambiente.
pub trait CloudAccount {
    /// Variables de entorno con las que los scripts actúan en ella.
    fn credentials(&self) -> Result<BTreeMap<String, String>, ProviderError>;
    fn secret(&self, credentials: &BTreeMap<String, String>, id: &str) -> Result<String, ProviderError>;
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// Algo no cuadra y seguir sería escribir donde no toca.
    #[error("{0}")]
    Refused(String),
    /// Sin sesión, sin permiso o sin la herramienta.
    #[error("{0}")]
    Unavailable(String),
}

/// Lo que se necesita del servidor de git, aparte de generar archivos.
pub trait RepoProvider {
    fn pull_request(&self, number: u64) -> Result<PullRequest, RepoError>;
    fn set_status(&self, sha: &str, state: CommitState, context: &str, description: &str) -> Result<(), RepoError>;
    fn variable(&self, name: &str) -> Result<Option<String>, RepoError>;
    /// Vacío si la rama no está protegida.
    fn required_checks(&self, branch: &str) -> Result<Vec<String>, RepoError>;
}

#[derive(Debug, Clone)]
pub struct PullRequest {
    pub head_sha: String,
    pub from_fork: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitState {
    Pending,
    Success,
    Failure,
    Error,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct RepoError(pub String);
