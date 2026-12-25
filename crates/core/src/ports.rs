//! Lo que el core pide a los adaptadores y lo que recibe de ellos.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::plan::ExecutionPlan;

pub trait ExecutionEngine {
    fn run(&self, plan: &ExecutionPlan, context: &RunContext, on_event: &EventSink) -> Result<RunReport, EngineError>;
}

/// Recibe eventos de varios stages a la vez.
pub type EventSink<'a> = dyn Fn(RunEvent) + Sync + 'a;

#[derive(Debug, Clone)]
pub struct RunContext {
    pub repo: PathBuf,
    pub jobs: usize,
    pub cancel: Arc<AtomicBool>,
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
