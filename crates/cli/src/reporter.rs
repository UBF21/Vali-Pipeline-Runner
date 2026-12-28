//! Los eventos del motor como texto. La salida de un paso solo se muestra si falla, salvo con `--verbose`.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use vali_core::plan::{ExecutionPlan, Omitted};
use vali_core::ports::{RunEvent, RunReport, StageStatus};

use crate::events::{event_json, finished_json, plan_json};

const KEPT_LINES: usize = 2000;

pub struct Reporter {
    verbose: bool,
    events: bool,
    /// Salida del paso en curso de cada stage. El candado también evita que se mezclen dos stages al imprimir.
    pending: Mutex<HashMap<String, Vec<String>>>,
}

impl Reporter {
    pub fn new(verbose: bool, events: bool) -> Self {
        Self { verbose, events, pending: Mutex::default() }
    }

    fn pending(&self) -> MutexGuard<'_, HashMap<String, Vec<String>>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn show(&self, event: RunEvent) {
        let mut pending = self.pending();
        if self.events {
            println!("{}", event_json(&event));
            return;
        }
        match event {
            RunEvent::Preparing(message) => println!("· {message}"),
            RunEvent::Warning(message) => println!("! {message}"),
            RunEvent::StageStarted { stage } => println!("▶ {stage}"),
            RunEvent::StepStarted { stage, step } if self.verbose => println!("[{stage}] ── {step}"),
            RunEvent::StepStarted { .. } => {}
            RunEvent::Output { stage, line } if self.verbose => println!("[{stage}] {line}"),
            RunEvent::Output { stage, line } => {
                let lines = pending.entry(stage).or_default();
                lines.push(line);
                // Un bucle ruidoso no debe agotar la memoria
                if lines.len() > 2 * KEPT_LINES {
                    lines.drain(..KEPT_LINES);
                }
            }
            RunEvent::StepFinished { stage, step, ok, elapsed } => {
                let lines = pending.remove(&stage).unwrap_or_default();
                println!("  {} {stage} / {step} ({})", if ok { "✓" } else { "✗" }, seconds(elapsed));
                if !ok {
                    lines.iter().for_each(|line| println!("    {line}"));
                }
            }
            RunEvent::StageProblem { stage, message } => {
                // Un paso interrumpido no llega a terminar: su salida es la única pista
                pending.remove(&stage).unwrap_or_default().iter().for_each(|line| println!("    {line}"));
                println!("  ✗ {stage}: {message}");
            }
            RunEvent::StageFinished { stage, status, elapsed } => {
                pending.remove(&stage);
                println!("{} {stage}: {} ({})", icon(status), label(status), seconds(elapsed));
            }
        }
    }

    pub fn plan(&self, plan: &ExecutionPlan) {
        if self.events {
            println!("{}", plan_json(plan));
        }
    }

    pub fn summary(&self, report: &RunReport, omitted: &[Omitted]) {
        if self.events {
            println!("{}", finished_json(report));
            return;
        }
        println!("\nResumen");
        for stage in &report.stages {
            println!("  {} {}: {} ({})", icon(stage.status), stage.name, label(stage.status), seconds(stage.elapsed));
        }
        for stage in omitted {
            println!("  - {}: no se ejecutó, {}", stage.stage, stage.reason);
        }
        let result = match (report.cancelled(), report.succeeded()) {
            (true, _) => "CANCELADO",
            (false, true) => "CORRECTO",
            (false, false) => "FALLÓ",
        };
        println!("Resultado: {result}");
    }
}

fn icon(status: StageStatus) -> &'static str {
    match status {
        StageStatus::Passed => "✓",
        StageStatus::Reported => "!",
        StageStatus::Failed | StageStatus::TimedOut => "✗",
        StageStatus::Skipped | StageStatus::Cancelled => "-",
    }
}

pub fn label(status: StageStatus) -> &'static str {
    match status {
        StageStatus::Passed => "correcto",
        StageStatus::Reported => "con hallazgos (solo informa)",
        StageStatus::Failed => "falló",
        StageStatus::TimedOut => "agotó su tiempo",
        StageStatus::Skipped => "omitido, falló una dependencia",
        StageStatus::Cancelled => "cancelado",
    }
}

fn seconds(elapsed: Duration) -> String {
    format!("{:.1} s", elapsed.as_secs_f64())
}
