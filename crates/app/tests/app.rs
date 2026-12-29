#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::process::Command;
use std::sync::mpsc::channel;

use vali_app::{Session, overview, run_log, runs};
use vali_core::history::{RunRecord, RunStore, StageRecord};
use vali_history_sqlite::SqliteStore;

const SPEC: &str = r#"{ "schemaVersion": 1, "name": "demo",
  "triggers": [{ "event": "push", "branches": ["main"] }],
  "stages": [
    { "name": "calidad", "steps": [{ "run": "true" }] },
    { "name": "build", "dependsOn": ["calidad"], "steps": [{ "run": "true" }] }
  ] }"#;

fn repo(spec: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".vali-pipeline")).unwrap();
    std::fs::write(dir.path().join(".vali-pipeline/spec.json"), spec).unwrap();
    dir
}

#[test]
fn the_overview_has_the_stages_with_their_dependencies() {
    let view = overview(repo(SPEC).path()).unwrap();
    assert_eq!((view.name.as_str(), view.valid), ("demo", true));
    let build = &view.stages[1];
    assert_eq!((build.name.as_str(), build.depends_on.clone()), ("build", vec!["calidad".to_owned()]));
    assert_eq!(build.events, ["push"]);
    assert_eq!(build.access, "none");
}

#[test]
fn a_spec_with_errors_is_shown_but_not_runnable() {
    let broken = SPEC.replace("[\"calidad\"]", "[\"no-existe\"]");
    let view = overview(repo(&broken).path()).unwrap();
    assert!(!view.valid && view.findings.iter().any(|f| f.level == "error"), "{:?}", view.findings);
}

#[test]
fn a_folder_without_spec_or_with_bad_json_says_why() {
    let empty = tempfile::tempdir().unwrap();
    assert!(overview(empty.path()).unwrap_err().contains("spec.json"));
    assert!(overview(repo("{").path()).is_err());
}

#[test]
fn reads_the_history_without_creating_it() {
    let dir = repo(SPEC);
    let database = dir.path().join(".vali-pipeline/history.db");
    assert!(runs(dir.path()).unwrap().is_empty());
    assert!(!database.exists(), "abrir un repo no escribe en él");

    let stage = StageRecord {
        name: "calidad".into(),
        status: "correcto".into(),
        millis: 1500,
        log: "hola".into(),
        offset_millis: Some(0),
        depends_on: Vec::new(),
    };
    let record = RunRecord {
        started_at: 10,
        commit: "abcdef012345".into(),
        event: "Push".into(),
        succeeded: true,
        cancelled: false,
        stages: vec![stage],
    };
    let id = SqliteStore::open(&database).unwrap().save(&record).unwrap();
    let list = runs(dir.path()).unwrap();
    assert_eq!((list[0].id, list[0].result, list[0].commit.as_str()), (id, "correcta", "abcdef0"));
    let log = run_log(dir.path(), id).unwrap();
    assert_eq!((log[0].name.as_str(), log[0].seconds, log[0].log.as_str()), ("calidad", 1.5, "hola"));
}

fn collect(command: Command) -> (Session, std::sync::mpsc::Receiver<String>) {
    let (sender, receiver) = channel();
    let session = Session::start(command, move |line| drop(sender.send(line))).unwrap();
    (session, receiver)
}

#[test]
fn a_session_streams_the_output_and_returns_the_exit_code() {
    let mut command = Command::new("git");
    command.arg("--version");
    let (session, lines) = collect(command);
    assert_eq!(session.wait(), Some(0));
    assert!(lines.iter().any(|l| l.starts_with("git version")));
}

#[test]
fn errors_of_the_process_are_streamed_too() {
    let mut command = Command::new("git");
    command.arg("no-such-command");
    let (session, lines) = collect(command);
    assert_ne!(session.wait(), Some(0));
    assert!(lines.iter().any(|l| l.contains("no-such-command")));
}

#[test]
fn cancelling_closes_the_input_of_the_process() {
    // Termina solo cuando se cierra su entrada
    let mut command = Command::new("git");
    command.args(["hash-object", "--stdin"]).current_dir(Path::new("."));
    let (session, _lines) = collect(command);
    let canceller = session.canceller();
    let waiting = std::thread::spawn(move || session.wait());
    canceller.cancel();
    assert_eq!(waiting.join().unwrap(), Some(0));
}

fn git(dir: &Path, args: &[&str]) -> String {
    let identity = ["-c", "user.name=Ana Ruiz", "-c", "user.email=ana@example.com"];
    let output = Command::new("git").arg("-C").arg(dir).args(identity).args(args).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn saved_run(dir: &Path, commit: &str, event: &str, stages: Vec<StageRecord>) -> i32 {
    let record = RunRecord {
        started_at: 10,
        commit: commit.into(),
        event: event.into(),
        succeeded: true,
        cancelled: false,
        stages,
    };
    SqliteStore::open(&dir.join(".vali-pipeline/history.db")).unwrap().save(&record).unwrap()
}

fn stage(name: &str, offset: Option<i64>, millis: i64, depends_on: &[&str]) -> StageRecord {
    StageRecord {
        name: name.into(),
        status: "correcto".into(),
        millis,
        log: String::new(),
        offset_millis: offset,
        depends_on: depends_on.iter().map(|d| (*d).to_owned()).collect(),
    }
}

#[test]
fn a_run_says_how_long_it_took_and_whose_commit_it_was() {
    let dir = repo(SPEC);
    git(dir.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(dir.path().join("notas.js"), "uno\ndos\n").unwrap();
    git(dir.path(), &["add", "notas.js"]);
    git(dir.path(), &["commit", "-qm", "valida notas"]);
    let sha = git(dir.path(), &["rev-parse", "HEAD"]);
    let stages = vec![stage("calidad", Some(0), 4000, &[]), stage("build", Some(4000), 2000, &["calidad"])];
    let id = saved_run(dir.path(), &sha, "Push", stages);

    let run = &runs(dir.path()).unwrap()[0];
    assert_eq!((run.seconds, run.subject.as_str(), run.author.as_str()), (6.0, "valida notas", "Ana Ruiz"));
    let log = run_log(dir.path(), id).unwrap();
    assert_eq!((log[1].offset, log[1].depends_on.clone()), (Some(4.0), vec!["calidad".to_owned()]));
    let files = vali_app::run_files(dir.path(), &sha[..7]);
    assert_eq!((files[0].path.as_str(), files[0].added, files[0].removed), ("notas.js", 2, 0));
}

#[test]
fn without_start_times_or_git_the_history_still_reads() {
    let dir = repo(SPEC);
    saved_run(dir.path(), "abc", "Push", vec![stage("calidad", None, 3000, &[]), stage("build", None, 2000, &[])]);

    let run = &runs(dir.path()).unwrap()[0];
    assert_eq!((run.seconds, run.subject.as_str()), (5.0, ""));
    assert!(vali_app::run_files(dir.path(), "abc").is_empty());
    // Un commit que empiece por guion no puede colarse como opción de git
    assert!(vali_app::run_files(dir.path(), "--output=x").is_empty());
}

#[test]
fn a_subfolder_of_a_repository_is_warned_because_the_whole_repository_runs() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    let inner = dir.path().join("servicio");
    std::fs::create_dir_all(inner.join(".vali-pipeline")).unwrap();
    std::fs::write(inner.join(".vali-pipeline/spec.json"), SPEC).unwrap();

    let warned = |path: &Path| overview(path).unwrap().findings.iter().any(|f| f.text.contains("subcarpeta"));

    assert!(warned(&inner));
    assert!(!warned(repo(SPEC).path()));
}

#[test]
fn file_names_with_accents_are_shown_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    std::fs::write(dir.path().join("Gestión.cs"), "uno\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "t"]);

    let files = vali_app::run_files(dir.path(), &git(dir.path(), &["rev-parse", "HEAD"]));

    assert_eq!(files[0].path, "Gestión.cs");
}
