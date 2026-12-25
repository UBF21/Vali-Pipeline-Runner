//! Orden y paralelismo de los stages. No sabe cómo se ejecuta cada uno.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::plan::{ExecutionPlan, PlannedStage};
use crate::ports::{RunReport, StageReport, StageStatus};

type Finished<'a> = HashMap<&'a str, (StageStatus, Duration)>;

pub fn run_stages<F>(plan: &ExecutionPlan, jobs: usize, cancel: &AtomicBool, run_stage: F) -> RunReport
where
    F: Fn(&PlannedStage) -> StageStatus + Sync,
{
    let mut finished: Finished = HashMap::new();
    let mut pending: Vec<&PlannedStage> = plan.stages.iter().collect();
    let (sender, receiver) = mpsc::channel();
    let run_stage = &run_stage;

    std::thread::scope(|scope| {
        let mut running = 0;
        loop {
            settle(&mut pending, &mut finished, cancel.load(Ordering::SeqCst));
            while running < jobs.max(1)
                && let Some(stage) = take_ready(&mut pending, &finished)
            {
                let sender = sender.clone();
                running += 1;
                scope.spawn(move || {
                    let start = Instant::now();
                    // Un pánico se convierte en fallo: si el hilo muriera en silencio, el bucle esperaría para siempre
                    let status = catch_unwind(AssertUnwindSafe(|| run_stage(stage))).unwrap_or(StageStatus::Failed);
                    let _ = sender.send((stage.name.as_str(), status, start.elapsed()));
                });
            }
            if running == 0 {
                break;
            }
            let Ok((name, status, elapsed)) = receiver.recv() else { break };
            running -= 1;
            finished.insert(name, (status, elapsed));
        }
    });
    report(plan, &finished)
}

/// Cierra los stages que ya no van a correr. Repite porque omitir uno puede omitir a los siguientes.
fn settle<'a>(pending: &mut Vec<&'a PlannedStage>, finished: &mut Finished<'a>, cancelled: bool) {
    loop {
        let before = pending.len();
        pending.retain(|stage| {
            let blocked =
                stage.depends_on.iter().any(|d| finished.get(d.as_str()).is_some_and(|(s, _)| !s.allows_dependents()));
            let status = match (cancelled, blocked) {
                (true, _) => StageStatus::Cancelled,
                (false, true) => StageStatus::Skipped,
                (false, false) => return true,
            };
            finished.insert(&stage.name, (status, Duration::ZERO));
            false
        });
        if pending.len() == before {
            return;
        }
    }
}

fn take_ready<'a>(pending: &mut Vec<&'a PlannedStage>, finished: &Finished) -> Option<&'a PlannedStage> {
    let ready = |stage: &&PlannedStage| stage.depends_on.iter().all(|d| finished.contains_key(d.as_str()));
    pending.iter().position(ready).map(|index| pending.remove(index))
}

fn report(plan: &ExecutionPlan, finished: &Finished) -> RunReport {
    let stage_report = |stage: &PlannedStage| {
        // Sin resultado solo puede ser un grafo con ciclos que no pasó por el validador
        let (status, elapsed) =
            finished.get(stage.name.as_str()).copied().unwrap_or((StageStatus::Skipped, Duration::ZERO));
        StageReport { name: stage.name.clone(), status, elapsed }
    };
    RunReport { stages: plan.stages.iter().map(stage_report).collect() }
}
