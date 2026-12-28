//! Códigos de salida y mensajes del binario. No necesita Docker.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::{Command, Output};

fn vali(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vali-pipeline")).args(args).output().unwrap()
}

fn example() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/ejemplos/aws-ecs.json")
}

#[test]
fn a_valid_spec_exits_with_0() {
    let output = vali(&["validate", "--spec", example().to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn an_invalid_spec_exits_with_2_and_names_the_rule() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("spec.json");
    let mut spec: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(example()).unwrap()).unwrap();
    spec["secrets"] = serde_json::json!([]);
    std::fs::write(&path, spec.to_string()).unwrap();

    for command in ["validate", "run"] {
        let output = vali(&[command, "--spec", path.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(2), "{command}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("V04"), "{command}");
    }
}

#[test]
fn a_missing_spec_exits_with_2() {
    let output = vali(&["validate", "--spec", "no-existe.json"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn generate_writes_files_that_check_accepts_until_they_change() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().to_str().unwrap().to_owned();
    let spec = example().to_str().unwrap().to_owned();
    let generate = |extra: &[&str]| {
        let mut args = vec!["generate", "--repo", &repo, "--spec", &spec];
        args.extend_from_slice(extra);
        vali(&args).status.code()
    };
    assert_eq!(generate(&[]), Some(0));
    assert_eq!(generate(&["--check"]), Some(0));

    let workflow = dir.path().join(".github/workflows/vali-pipeline.yml");
    let stale = dir.path().join(".vali-pipeline/generated/viejo.sh");
    std::fs::copy(&workflow, &stale).unwrap();
    assert_eq!(generate(&["--check"]), Some(1));
    assert_eq!(generate(&[]), Some(0));
    assert!(!stale.exists());

    std::fs::write(&workflow, "name: escrito a mano\n").unwrap();
    assert_eq!(generate(&[]), Some(3), "no pisa un archivo ajeno");
}

#[test]
fn each_provider_keeps_its_own_file_and_they_share_the_scripts() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().to_str().unwrap().to_owned();
    let spec = example().to_str().unwrap().to_owned();
    let generate = |extra: &[&str]| {
        let mut args = vec!["generate", "--repo", &repo, "--spec", &spec];
        args.extend_from_slice(extra);
        vali(&args).status.code()
    };
    assert_eq!(generate(&["--provider", "gitlab"]), Some(0));
    let github = dir.path().join(".github/workflows/vali-pipeline.yml");
    let gitlab = dir.path().join(".gitlab-ci.yml");
    assert!(gitlab.exists() && !github.exists(), "solo el pedido");

    assert_eq!(generate(&["--provider", "github"]), Some(0));
    assert!(gitlab.exists() && github.exists());
    assert_eq!(generate(&["--check"]), Some(0));

    std::fs::write(
        &gitlab,
        format!(
            "{}
",
            std::fs::read_to_string(&gitlab).unwrap()
        ),
    )
    .unwrap();
    assert_eq!(generate(&["--check"]), Some(1), "se comprueban los dos");
}

#[test]
fn generate_keeps_files_it_cannot_read_and_survives_a_rename_by_case() {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("spec.json");
    let generate = |stage: &str| {
        let text = format!(
            r#"{{"schemaVersion":1,"name":"x","triggers":[{{"event":"push"}}],"stages":[{{"name":"{stage}","steps":[{{"run":"true"}}]}}]}}"#
        );
        std::fs::write(&spec, text).unwrap();
        vali(&["generate", "--repo", dir.path().to_str().unwrap(), "--spec", spec.to_str().unwrap()]).status.code()
    };
    assert_eq!(generate("Test"), Some(0));
    let binary = dir.path().join(".vali-pipeline/generated/ajeno.bin");
    std::fs::write(&binary, [0xff, 0xfe, 0x00]).unwrap();

    assert_eq!(generate("test"), Some(0));
    assert!(binary.exists(), "no es nuestro");
    assert!(dir.path().join(".vali-pipeline/generated/test/01.sh").exists());
}

fn repo_with(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    for args in [&["init", "-q"][..], &["add", "."]] {
        assert!(Command::new("git").arg("-C").arg(dir.path()).args(args).status().unwrap().success());
    }
    dir
}

const PACKAGE: &str = r#"{ "scripts": { "test": "node --test", "lint": "eslint ." } }"#;

#[test]
fn init_writes_a_valid_spec_from_what_the_repo_has() {
    let dir = repo_with(&[("package.json", PACKAGE), ("package-lock.json", "{}"), ("test/a.test.js", "")]);
    let repo = dir.path().to_str().unwrap();
    let code = |args: &[&str]| vali(&[args, &["--repo", repo]].concat()).status.code();
    let spec = || std::fs::read_to_string(dir.path().join(".vali-pipeline/spec.json")).unwrap();

    assert_eq!(code(&["init", "--yes"]), Some(0));
    assert_eq!(code(&["validate"]), Some(0));
    assert!(spec().contains("npm test") && spec().contains("npm run lint"), "{}", spec());
    assert!(std::fs::read_to_string(dir.path().join(".gitignore")).unwrap().contains("history.db"));
    assert_eq!(code(&["init", "--yes"]), Some(4), "no pisa un spec");
    assert_eq!(code(&["templates", "add", "imagen"]), Some(4), "no hay Dockerfile");

    std::fs::write(dir.path().join("Dockerfile"), "FROM alpine").unwrap();
    assert!(Command::new("git").arg("-C").arg(dir.path()).args(["add", "."]).status().unwrap().success());
    assert_eq!(code(&["templates", "add", "imagen"]), Some(0));
    assert_eq!(code(&["validate"]), Some(0));
    assert_eq!(code(&["templates", "add", "imagen"]), Some(2), "nombre de stage repetido");
}

#[test]
fn init_does_not_invent_tests() {
    let dir = repo_with(&[("package.json", PACKAGE), ("package-lock.json", "{}")]);
    let output = vali(&["init", "--yes", "--repo", dir.path().to_str().unwrap()]);
    let spec = std::fs::read_to_string(dir.path().join(".vali-pipeline/spec.json")).unwrap();
    assert!(!spec.contains("npm test"), "{spec}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("Tests:"));
}

#[test]
fn infra_writes_terraform_once_and_takes_the_port_from_the_dockerfile() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().to_str().unwrap().to_owned();
    let spec = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/ejemplos/aws-ecs.json");
    let infra = || vali(&["infra", "--repo", &repo, "--spec", spec]).status.code();
    assert_eq!(infra(), Some(2), "sin EXPOSE no se inventa el puerto");

    std::fs::write(
        dir.path().join("Dockerfile"),
        "FROM alpine
EXPOSE 8081/tcp
",
    )
    .unwrap();
    assert_eq!(infra(), Some(0));
    let dev = std::fs::read_to_string(dir.path().join("infra/terraform/envs/dev/main.tf")).unwrap();
    assert!(dev.contains("port          = 8081"), "{dev}");
    assert_eq!(infra(), Some(4), "no pisa Terraform existente");
}

#[test]
#[ignore = "requiere Docker"]
fn with_an_open_input_the_run_still_finishes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".vali-pipeline")).unwrap();
    let spec = r#"{ "schemaVersion": 1, "name": "t", "triggers": [{ "event": "pullRequest" }],
        "stages": [{ "name": "a", "steps": [{ "run": "true" }] }] }"#;
    std::fs::write(dir.path().join(".vali-pipeline/spec.json"), spec).unwrap();
    let git = |args: &[&str]| {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let status = std::process::Command::new("git").arg("-C").arg(dir.path()).args(identity).args(args).status();
        assert!(status.unwrap().success());
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "t"]);

    // La entrada queda abierta, como la deja la aplicación mientras no se cancela
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_vali-pipeline"))
        .args(["run", "--cancel-on-stdin", "--repo"])
        .arg(dir.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(120);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if std::time::Instant::now() > limit {
            child.kill().unwrap();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    assert_eq!(status.and_then(|s| s.code()), Some(0), "se quedó esperando la entrada");
}

#[test]
#[ignore = "requiere Docker"]
fn with_events_the_run_is_told_as_json_lines() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".vali-pipeline")).unwrap();
    let spec = r#"{ "schemaVersion": 1, "name": "t", "triggers": [{ "event": "pullRequest" }],
        "stages": [{ "name": "a", "steps": [{ "run": "echo hola" }] }] }"#;
    std::fs::write(dir.path().join(".vali-pipeline/spec.json"), spec).unwrap();
    let git = |args: &[&str]| {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let status = std::process::Command::new("git").arg("-C").arg(dir.path()).args(identity).args(args).status();
        assert!(status.unwrap().success());
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "t"]);

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_vali-pipeline"))
        .args(["run", "--events", "--repo"])
        .arg(dir.path())
        .output()
        .unwrap();

    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let events: Vec<serde_json::Value> = text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect();
    let kinds: Vec<&str> = events.iter().filter_map(|e| e["type"].as_str()).collect();
    assert_eq!(kinds.first(), Some(&"plan"), "{text}");
    assert_eq!(kinds.last(), Some(&"finished"), "{text}");
    assert!(events.iter().any(|e| e["type"] == "output" && e["line"] == "hola"), "{text}");
}
