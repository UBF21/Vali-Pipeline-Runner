#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;
use vali_core::plan::{ExecutionPlan, compile};
use vali_core::ports::{RunReport, StageStatus};
use vali_core::scheduler::run_stages;
use vali_core::spec::{Event, PipelineSpec};

/// `("b", &["a"])`: el stage b depende de a.
fn plan(stages: &[(&str, &[&str])]) -> ExecutionPlan {
    let stages: Vec<_> = stages
        .iter()
        .map(|(name, deps)| json!({ "name": name, "dependsOn": deps, "steps": [{ "run": "true" }] }))
        .collect();
    let spec = json!({ "schemaVersion": 1, "name": "x", "triggers": [{ "event": "push" }], "stages": stages });
    compile(&PipelineSpec::from_json(&spec.to_string()).unwrap(), Event::Push).unwrap()
}

fn status(report: &RunReport, name: &str) -> StageStatus {
    report.stages.iter().find(|s| s.name == name).unwrap().status
}

#[test]
fn respects_dependencies() {
    let plan = plan(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]);
    let order = Mutex::new(Vec::new());
    let report = run_stages(&plan, 4, &AtomicBool::new(false), |stage| {
        order.lock().unwrap().push(stage.name.clone());
        StageStatus::Passed
    });
    assert_eq!(*order.lock().unwrap(), ["a", "b", "c"]);
    assert!(report.succeeded());
}

#[test]
fn a_failure_skips_dependents_but_not_the_rest() {
    let plan = plan(&[("a", &[]), ("b", &["a"]), ("c", &["b"]), ("libre", &[])]);
    let report = run_stages(&plan, 1, &AtomicBool::new(false), |stage| {
        if stage.name == "a" { StageStatus::Failed } else { StageStatus::Passed }
    });
    assert_eq!(status(&report, "b"), StageStatus::Skipped);
    assert_eq!(status(&report, "c"), StageStatus::Skipped);
    assert_eq!(status(&report, "libre"), StageStatus::Passed);
    assert!(!report.succeeded());
}

#[test]
fn a_reported_failure_does_not_stop_anything() {
    let plan = plan(&[("a", &[]), ("b", &["a"])]);
    let report = run_stages(&plan, 1, &AtomicBool::new(false), |stage| {
        if stage.name == "a" { StageStatus::Reported } else { StageStatus::Passed }
    });
    assert_eq!(status(&report, "b"), StageStatus::Passed);
    assert!(report.succeeded());
}

#[test]
fn runs_in_parallel_up_to_the_limit() {
    let plan = plan(&[("a", &[]), ("b", &[]), ("c", &[]), ("d", &[])]);
    let (running, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
    run_stages(&plan, 2, &AtomicBool::new(false), |_| {
        peak.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        // Espera a su pareja, con tope, para no depender de la velocidad de la máquina
        let start = Instant::now();
        while peak.load(Ordering::SeqCst) < 2 && start.elapsed() < Duration::from_secs(5) {
            std::thread::yield_now();
        }
        running.fetch_sub(1, Ordering::SeqCst);
        StageStatus::Passed
    });
    assert_eq!(peak.load(Ordering::SeqCst), 2);
}

#[test]
fn cancelling_does_not_start_more_stages() {
    let plan = plan(&[("a", &[]), ("b", &["a"]), ("c", &[])]);
    let cancel = AtomicBool::new(false);
    let report = run_stages(&plan, 1, &cancel, |_| {
        cancel.store(true, Ordering::SeqCst);
        StageStatus::Cancelled
    });
    assert!(report.stages.iter().all(|s| s.status == StageStatus::Cancelled));
    assert!(report.cancelled());
}

#[test]
fn a_panic_in_a_stage_is_a_failure_not_a_hang() {
    let plan = plan(&[("a", &[]), ("b", &["a"])]);
    let report = run_stages(&plan, 2, &AtomicBool::new(false), |_| panic!("fallo interno"));
    assert_eq!(status(&report, "a"), StageStatus::Failed);
    assert_eq!(status(&report, "b"), StageStatus::Skipped);
}
