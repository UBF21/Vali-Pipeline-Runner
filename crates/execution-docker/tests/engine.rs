//! Contra Docker real: `cargo test -- --ignored`.
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;
use vali_core::plan::compile;
use vali_core::ports::{EngineError, ExecutionEngine, RunContext, RunEvent, RunReport, StageStatus};
use vali_core::spec::{Event, PipelineSpec};
use vali_execution_docker::DockerEngine;

struct Run {
    report: RunReport,
    events: Vec<RunEvent>,
}

impl Run {
    fn status(&self, name: &str) -> StageStatus {
        self.report.stages.iter().find(|s| s.name == name).unwrap().status
    }

    fn output(&self) -> String {
        let lines = self.events.iter().filter_map(|e| match e {
            RunEvent::Output { line, .. } => Some(line.as_str()),
            RunEvent::StageProblem { message, .. } => Some(message.as_str()),
            _ => None,
        });
        lines.collect::<Vec<_>>().join("\n")
    }
}

fn git(repo: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=true"];
    assert!(Command::new("git").arg("-C").arg(repo).args(identity).args(args).status().unwrap().success());
}

fn repo() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "uno\ndos\n").unwrap();
    git(dir.path(), &["init", "-q"]);
    // Mismo remoto para que todas las pruebas compartan una caché
    git(dir.path(), &["remote", "add", "origin", "https://example.com/vali-pruebas.git"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "primero"]);
    git(dir.path(), &["commit", "-qm", "segundo", "--allow-empty"]);
    dir
}

fn run_in(repo: &Path, stages: Value, cancel: Arc<AtomicBool>) -> Result<Run, EngineError> {
    let spec = json!({ "schemaVersion": 1, "name": "prueba", "triggers": [{ "event": "push" }],
        "images": [{ "name": "app" }], "stages": stages });
    let plan = compile(&PipelineSpec::from_json(&spec.to_string()).unwrap(), Event::Push).unwrap();
    let events = Mutex::new(Vec::new());
    let context = RunContext {
        repo: repo.to_owned(),
        jobs: 2,
        commit: None,
        dirty: false,
        cancel,
        sensitive: Default::default(),
    };
    let report = DockerEngine.run(&plan, &context, &|e| events.lock().unwrap().push(e))?;
    Ok(Run { report, events: events.into_inner().unwrap() })
}

fn run(stages: Value) -> Run {
    run_in(repo().path(), stages, Arc::default()).unwrap()
}

#[test]
#[ignore = "necesita Docker"]
fn runs_the_clean_commit_not_the_working_tree() {
    let repo = repo();
    std::fs::write(repo.path().join("a.txt"), "cambio sin commit\r\n").unwrap();
    std::fs::write(repo.path().join("nuevo.txt"), "x").unwrap();
    let stages = json!([
        { "name": "corto", "steps": [{ "run": "cat a.txt; ls; echo commits=$(git rev-list --count HEAD)" }] },
        { "name": "completo", "history": "full", "steps": [{ "run": "echo historia=$(git rev-list --count HEAD)" }] }
    ]);
    let run = run_in(repo.path(), stages, Arc::default()).unwrap();
    let output = run.output();
    assert!(run.report.succeeded(), "{output}");
    assert!(output.contains("uno") && !output.contains("cambio") && !output.contains("nuevo.txt"), "{output}");
    assert!(output.contains("commits=1") && output.contains("historia=2"), "{output}");
    assert!(run.events.iter().any(|e| matches!(e, RunEvent::Warning(w) if w.contains("sin commit"))));
}

#[test]
#[ignore = "necesita Docker"]
fn failures_follow_the_stage_policy() {
    let run = run(json!([
        { "name": "corta", "steps": [{ "run": "false\necho no-debe-salir" }, { "run": "echo tampoco" }] },
        { "name": "sigue", "failFast": false, "steps": [{ "run": "exit 3" }, { "run": "echo llega" }] },
        { "name": "avisa", "mode": "report", "steps": [{ "run": "exit 1" }] },
        { "name": "bloqueado", "dependsOn": ["corta"], "steps": [{ "run": "echo jamas" }] },
        { "name": "libre", "dependsOn": ["avisa"], "steps": [{ "run": "echo libre-corre" }] }
    ]));
    let output = run.output();
    assert_eq!(run.status("corta"), StageStatus::Failed);
    assert_eq!(run.status("sigue"), StageStatus::Failed);
    assert_eq!(run.status("avisa"), StageStatus::Reported);
    assert_eq!(run.status("bloqueado"), StageStatus::Skipped);
    assert_eq!(run.status("libre"), StageStatus::Passed);
    assert!(output.contains("llega") && output.contains("libre-corre"), "{output}");
    assert!(!output.contains("no-debe-salir") && !output.contains("tampoco") && !output.contains("jamas"), "{output}");
}

#[test]
#[ignore = "necesita Docker"]
fn stages_share_only_declared_artifacts() {
    let run = run(json!([
        { "name": "produce", "produces": [{ "name": "dist", "path": "salida/dist" }],
          "steps": [{ "run": "mkdir -p salida/dist && echo hecho > salida/dist/x && echo secreto > otro" }] },
        { "name": "consume", "dependsOn": ["produce"], "consumes": ["dist"], "image": "alpine:3",
          "steps": [{ "run": "cat salida/dist/x; [ ! -e otro ] && echo aislado" }] }
    ]));
    let output = run.output();
    assert!(run.report.succeeded(), "{output}");
    assert!(output.contains("hecho") && output.contains("aislado"), "{output}");
}

#[test]
#[ignore = "necesita Docker"]
fn a_missing_artifact_or_service_is_a_failure_even_in_report_mode() {
    let run = run(json!([
        { "name": "artefacto", "mode": "report", "produces": [{ "name": "dist", "path": "no-existe" }],
          "steps": [{ "run": "true" }] },
        { "name": "servicio", "mode": "report", "services": [{ "name": "db", "image": "vali-no-existe:0" }],
          "steps": [{ "run": "true" }] }
    ]));
    assert_eq!(run.status("artefacto"), StageStatus::Failed);
    assert_eq!(run.status("servicio"), StageStatus::Failed);
    assert!(run.output().contains("no-existe"), "{}", run.output());
}

#[test]
#[ignore = "necesita Docker"]
fn services_answer_on_localhost_and_by_name() {
    let run = run(json!([{ "name": "bd", "image": "postgres:17-alpine",
        "services": [{ "name": "postgres", "image": "postgres:17-alpine", "ready": "pg_isready -U postgres",
            "env": { "POSTGRES_PASSWORD": { "value": "x" } } }],
        "steps": [{ "run": "pg_isready -h localhost && pg_isready -h postgres" }] }]));
    assert!(run.report.succeeded(), "{}", run.output());
}

#[test]
#[ignore = "necesita Docker"]
fn a_hung_stage_times_out() {
    let start = Instant::now();
    let run = run(json!([{ "name": "colgado", "timeoutSeconds": 15, "steps": [{ "run": "sleep 600" }] }]));
    assert_eq!(run.status("colgado"), StageStatus::TimedOut);
    assert!(start.elapsed() < Duration::from_secs(120));
}

#[test]
#[ignore = "necesita Docker"]
fn cancelling_stops_and_cleans() {
    let (repo, cancel) = (repo(), Arc::new(AtomicBool::new(false)));
    let stages = json!([{ "name": "largo", "steps": [{ "run": "sleep 600" }] }]);
    let signal = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        signal.store(true, Ordering::SeqCst);
    });
    match run_in(repo.path(), stages, cancel) {
        Ok(run) => assert!(run.report.cancelled()),
        Err(e) => assert!(matches!(e, EngineError::Cancelled)),
    }
}

#[test]
#[ignore = "necesita Docker"]
fn builds_an_image_from_inside_a_stage() {
    let repo = repo();
    std::fs::write(repo.path().join("Dockerfile"), "FROM alpine:3\nCOPY a.txt /\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-qm", "imagen"]);
    let stages = json!([{ "name": "imagen", "docker": true, "steps": [
        { "action": "BuildImage", "params": { "image": "app" } },
        { "run": "docker run --rm \"vali-local/app:sha-$VALI_SHORT_SHA\" cat /a.txt" }] }]);
    let run = run_in(repo.path(), stages, Arc::default()).unwrap();
    assert!(run.report.succeeded() && run.output().contains("dos"), "{}", run.output());
}

#[test]
#[ignore = "necesita Docker"]
fn report_mode_does_not_hide_a_check_that_never_ran() {
    let run = run(json!([
        { "name": "falta", "mode": "report", "steps": [{ "run": "herramienta-que-no-existe" }] },
        { "name": "muerto", "mode": "report", "steps": [{ "run": "kill -9 $$" }] }
    ]));
    assert_eq!(run.status("falta"), StageStatus::Failed, "{}", run.output());
    assert_eq!(run.status("muerto"), StageStatus::Failed, "{}", run.output());
}

#[test]
#[ignore = "necesita Docker"]
fn a_service_that_dies_fails_the_stage() {
    let run = run(json!([{ "name": "bd", "services": [{ "name": "db", "image": "alpine:3" }],
        "steps": [{ "run": "sleep 3" }] }]));
    assert_eq!(run.status("bd"), StageStatus::Failed, "{}", run.output());
}

#[test]
#[ignore = "necesita Docker"]
fn containers_created_by_a_step_die_with_the_stage() {
    let run = run(json!([{ "name": "hijos", "docker": true, "steps": [
        { "run": "docker run -d --name vali-huerfano alpine:3 sleep 600" },
        { "run": "docker run --rm -v \"$PWD:/r\" alpine:3 cat /r/a.txt" }] }]));
    assert!(run.report.succeeded() && run.output().contains("dos"), "{}", run.output());
    let host = Command::new("docker").args(["ps", "-aq", "--filter", "name=vali-huerfano"]).output().unwrap();
    assert!(host.stdout.is_empty(), "el contenedor llegó al Docker de la máquina");
}

#[test]
#[ignore = "necesita Docker"]
fn each_stage_has_its_own_cache_and_artifacts() {
    let write = json!([{ "name": "escribe", "steps": [{ "run": "echo x > /cache/marca" }] }]);
    assert!(run(write).report.succeeded());
    let run = run(json!([
        { "name": "escribe", "steps": [{ "run": "[ -f /cache/marca ] && echo persiste" }] },
        { "name": "otro", "steps": [{ "run": "[ ! -e /cache/marca ] && echo aislado" }] },
        { "name": "produce", "produces": [{ "name": "dist", "path": "a.txt" }], "steps": [{ "run": "true" }] },
        { "name": "curioso", "dependsOn": ["produce"], "steps": [{ "run": "[ ! -e /artifacts ] && echo sin-artefactos" }] }
    ]));
    let output = run.output();
    assert!(run.report.succeeded(), "{output}");
    assert!(output.contains("persiste") && output.contains("aislado") && output.contains("sin-artefactos"), "{output}");
}

#[test]
#[ignore = "necesita Docker"]
fn a_reported_stage_still_hands_over_its_artifacts() {
    let run = run(json!([
        { "name": "a", "mode": "report", "produces": [{ "name": "d", "path": "a.txt" }], "steps": [{ "run": "exit 1" }] },
        { "name": "b", "dependsOn": ["a"], "consumes": ["d"], "steps": [{ "run": "cat a.txt" }] }
    ]));
    assert_eq!(run.status("b"), StageStatus::Passed, "{}", run.output());
}

#[test]
#[ignore = "necesita Docker"]
fn dirty_includes_the_working_tree_but_not_ignored_files_or_local_secrets() {
    let repo = repo();
    let write = |name: &str, text: &str| std::fs::write(repo.path().join(name), text).unwrap();
    std::fs::create_dir(repo.path().join(".vali-pipeline")).unwrap();
    write(".gitignore", "ignorado.txt\n");
    write("a.txt", "cambio\n");
    write("nuevo.txt", "x");
    write("ignorado.txt", "x");
    write(".vali-pipeline/secrets.dev.local.env", "A=b");
    std::fs::create_dir_all(repo.path().join("api/.vali-pipeline")).unwrap();
    write("api/.vali-pipeline/secrets.qa.local.env", "A=b");
    let spec = json!({ "schemaVersion": 1, "name": "prueba", "triggers": [{ "event": "push" }],
        "stages": [{ "name": "ver", "steps": [{ "run": "cat a.txt; find . -type f -not -path './.git/*'" }] }] });
    let plan = compile(&PipelineSpec::from_json(&spec.to_string()).unwrap(), Event::Push).unwrap();
    let events = Mutex::new(Vec::new());
    let context = RunContext {
        repo: repo.path().to_owned(),
        jobs: 1,
        commit: None,
        dirty: true,
        cancel: Arc::default(),
        sensitive: Default::default(),
    };
    let report = DockerEngine.run(&plan, &context, &|e| events.lock().unwrap().push(e)).unwrap();
    let run = Run { report, events: events.into_inner().unwrap() };
    let output = run.output();
    assert!(output.contains("cambio") && output.contains("./nuevo.txt"), "{output}");
    assert!(!output.contains("./ignorado.txt") && !output.contains("/secrets."), "{output}");
    let refs = Command::new("git").arg("-C").arg(repo.path()).args(["for-each-ref", "refs/vali"]).output().unwrap();
    assert!(refs.stdout.is_empty(), "la referencia temporal se borra");
}
