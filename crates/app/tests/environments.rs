#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::process::Command;

use vali_app::environments;
use vali_core::history::{RunRecord, RunStore};
use vali_history_sqlite::SqliteStore;

const SPEC: &str = r#"{ "schemaVersion": 1, "name": "demo", "triggers": [{ "event": "push" }],
  "images": [{ "name": "api" }],
  "environments": [{ "name": "oficina", "branch": "main", "deployEnabled": true,
    "identity": { "kind": "ssh", "host": "10.0.0.5", "user": "u", "keyPathVariable": "K", "hostKeyFingerprint": "SHA256:x" },
    "registry": { "kind": "ssh-transfer", "keepVersions": 2 },
    "target": { "kind": "ssh-compose", "remotePath": "/srv/api", "composeFile": "docker-compose.yml", "service": "api" } }],
  "stages": [
    { "name": "calidad", "steps": [{ "run": "true" }] },
    { "name": "desplegar", "access": "deploy", "dependsOn": ["calidad"], "steps": [{ "action": "DeployApp", "params": { "image": "api" } }] }
  ] }"#;

fn git(dir: &Path, args: &[&str]) -> String {
    let identity = ["-c", "user.name=Ana Ruiz", "-c", "user.email=ana@example.com"];
    let output = Command::new("git").arg("-C").arg(dir).args(identity).args(args).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn commit(dir: &Path, subject: &str) -> String {
    git(dir, &["commit", "-q", "--allow-empty", "-m", subject]);
    git(dir, &["rev-parse", "HEAD"])
}

fn record(dir: &Path, commit: &str, event: &str, succeeded: bool) {
    let record = RunRecord {
        started_at: 10,
        commit: commit.into(),
        event: event.into(),
        succeeded,
        cancelled: false,
        stages: Vec::new(),
    };
    SqliteStore::open(&dir.join(".vali-pipeline/history.db")).unwrap().save(&record).unwrap();
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".vali-pipeline")).unwrap();
    std::fs::write(dir.path().join(".vali-pipeline/spec.json"), SPEC).unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    dir
}

#[test]
fn an_environment_never_deployed_says_so() {
    let dir = repo();
    commit(dir.path(), "inicio");

    let view = environments(dir.path()).unwrap().remove(0);

    assert_eq!((view.name.as_str(), view.kind, view.place.as_str()), ("oficina", "VPS", "10.0.0.5"));
    assert!(view.current.is_none() && view.previous.is_none() && view.pending.is_empty());
    assert_eq!(view.steps, ["calidad", "desplegar"]);
}

#[test]
fn what_is_deployed_and_what_waits_come_from_the_history_and_git() {
    let dir = repo();
    let first = commit(dir.path(), "uno");
    let second = commit(dir.path(), "dos");
    record(dir.path(), &first, "deploy oficina", true);
    record(dir.path(), &second, "deploy oficina", true);
    record(dir.path(), &second, "deploy oficina", false);
    record(dir.path(), &second, "deploy otro", true);
    commit(dir.path(), "tres");

    let view = environments(dir.path()).unwrap().remove(0);

    assert_eq!(view.current.unwrap().subject, "dos");
    assert_eq!(view.previous.unwrap().subject, "uno");
    assert_eq!(view.pending.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["tres"]);
}

#[test]
fn a_rollback_goes_back_to_the_version_before() {
    let dir = repo();
    let first = commit(dir.path(), "uno");
    let second = commit(dir.path(), "dos");
    record(dir.path(), &first, "deploy oficina", true);
    record(dir.path(), &second, "deploy oficina", true);
    record(dir.path(), &second, "rollback oficina", true);

    let view = environments(dir.path()).unwrap().remove(0);

    assert_eq!(view.current.unwrap().subject, "uno");
    assert!(view.previous.is_none());
    assert_eq!(view.pending.len(), 1);
}

#[test]
fn a_commit_says_how_far_it_got() {
    let dir = repo();
    let first = commit(dir.path(), "uno");
    let second = commit(dir.path(), "dos");
    record(dir.path(), &second, "deploy oficina", true);
    let third = commit(dir.path(), "tres");

    let reach = |sha: &str| vali_app::reach(dir.path(), sha).unwrap().remove(0).reached;

    assert!(reach(&first), "va incluido en lo desplegado");
    assert!(reach(&second[..7]));
    assert!(!reach(&third));
    assert!(!reach("--all"), "no puede colarse como opción de git");
}

#[test]
fn the_deploy_command_only_takes_known_actions_and_environments() {
    let dir = repo();
    let command = |action: &str, environment: &str, confirm: Option<&str>| {
        vali_app::deploy_command(Path::new("cli"), dir.path(), action, environment, confirm)
            .map(|c| c.get_args().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>())
    };

    let args = command("rollback", "oficina", Some("oficina")).unwrap();

    assert_eq!(args[0], "rollback");
    assert!(args.windows(2).any(|w| w == ["--environment", "oficina"]));
    assert!(args.windows(2).any(|w| w == ["--confirm", "oficina"]));
    assert!(args.contains(&"--events".to_owned()) && args.contains(&"--cancel-on-stdin".to_owned()));
    assert!(!command("deploy", "oficina", None).unwrap().contains(&"--confirm".to_owned()));
    assert!(command("clean", "oficina", None).is_err());
    assert!(command("deploy", "--force-local", None).is_err());
}

#[test]
fn a_branch_that_cannot_be_compared_is_not_reported_as_up_to_date() {
    let dir = repo();
    let first = commit(dir.path(), "uno");
    record(dir.path(), &first, "deploy oficina", true);
    git(dir.path(), &["branch", "-m", "otra"]);

    let view = environments(dir.path()).unwrap().remove(0);

    assert!(!view.compared && view.pending.is_empty());

    git(dir.path(), &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    assert!(environments(dir.path()).unwrap().remove(0).compared, "vale la rama del remoto");
}

#[test]
fn a_local_branch_left_behind_does_not_hide_what_the_remote_has() {
    let dir = repo();
    let first = commit(dir.path(), "uno");
    record(dir.path(), &first, "deploy oficina", true);
    commit(dir.path(), "dos");
    git(dir.path(), &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(dir.path(), &["reset", "-q", "--keep", &first]);

    let view = environments(dir.path()).unwrap().remove(0);

    assert_eq!(view.pending.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["dos"]);
}
