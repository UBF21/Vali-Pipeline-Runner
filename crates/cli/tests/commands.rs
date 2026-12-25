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
