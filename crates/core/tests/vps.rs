#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vali_core::plan::{ExecutionPlan, PlanError, PlannedStage, compile_deploy, compile_rollback};
use vali_core::spec::PipelineSpec;
use vali_core::validate::{has_errors, validate};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../docs/ejemplos/vps-ssh.json")).unwrap()
}

fn private() -> Value {
    let mut value = example();
    value["environments"][0]["registry"] = json!({
        "kind": "private", "url": "registry.example.com", "repository": "team/api",
        "username": "ci", "passwordSecret": "REGISTRY_PASSWORD"
    });
    let secret = json!({ "name": "REGISTRY_PASSWORD", "source": { "kind": "native" } });
    value["secrets"].as_array_mut().unwrap().push(secret);
    value
}

fn spec(value: &Value) -> PipelineSpec {
    PipelineSpec::from_json(&value.to_string()).unwrap()
}

fn deploy(value: &Value) -> Result<ExecutionPlan, PlanError> {
    compile_deploy(&spec(value), "prod")
}

fn stage<'a>(plan: &'a ExecutionPlan, name: &str) -> &'a PlannedStage {
    plan.stages.iter().find(|s| s.name == name).unwrap()
}

#[test]
fn the_server_reaches_the_scripts_as_variables() {
    let deployment = deploy(&example()).unwrap().deployment.unwrap();
    let variable = |name: &str| deployment.variables.get(name).map(String::as_str);
    assert_eq!(variable("VALI_SSH_HOST"), Some("10.0.0.5"));
    assert_eq!(variable("VALI_SSH_PORT"), Some("22"));
    assert_eq!(variable("VALI_SSH_USER"), Some("deploy"));
    assert_eq!(variable("VALI_REMOTE_PATH"), Some("/opt/api-ejemplo"));
    assert_eq!(variable("VALI_COMPOSE_FILE"), Some("docker-compose.prod.yml"));
    assert_eq!(variable("VALI_SERVICE"), Some("api"));
    assert_eq!(variable("VALI_KEEP"), Some("3"));
}

#[test]
fn a_vps_needs_no_cloud_tools() {
    let plan = deploy(&example()).unwrap();
    assert!(plan.stages.iter().all(|s| !s.tools.contains_key("aws-cli")));
    let rollback = compile_rollback(&spec(&example()), "prod").unwrap();
    assert!(rollback.stages[0].tools.is_empty());
}

#[test]
fn without_internet_the_image_travels_over_ssh() {
    let plan = deploy(&example()).unwrap();
    let publish = &stage(&plan, "publicar").steps[2].script;
    assert!(publish.contains("docker save") && publish.contains("docker load"), "{publish}");
    assert!(!publish.contains("docker push"), "{publish}");
    let activate = &stage(&plan, "desplegar").steps[1].script;
    assert!(activate.contains("--pull never"), "el servidor no debe intentar descargar: {activate}");
}

#[test]
fn with_a_private_registry_the_server_pulls() {
    let plan = deploy(&private()).unwrap();
    let publish = &stage(&plan, "publicar").steps[2];
    assert!(publish.script.contains("docker push"), "{}", publish.script);
    assert_eq!(publish.secrets["VALI_REGISTRY_PASSWORD"], "REGISTRY_PASSWORD");
    let activate = &stage(&plan, "desplegar").steps[1];
    assert!(activate.script.contains("pull \"$VALI_SERVICE\""), "{}", activate.script);
    assert!(activate.script.contains("--password-stdin"), "la contraseña no va en los argumentos");
}

#[test]
fn the_host_is_verified_and_a_failed_start_goes_back() {
    let plan = deploy(&example()).unwrap();
    let activate = &stage(&plan, "desplegar").steps[1].script;
    for needed in ["VALI_SSH_FINGERPRINT", "StrictHostKeyChecking=yes", "--wait", "se volvió a"] {
        assert!(activate.contains(needed), "falta {needed}: {activate}");
    }
}

#[test]
fn a_vps_rollback_refuses_after_a_deploy_that_did_not_complete() {
    let plan = compile_rollback(&spec(&example()), "prod").unwrap();
    let script = &plan.stages[0].steps[0].script;
    assert!(script.contains(".previous") && script.contains("no se completó"), "{script}");
}

#[test]
fn unsafe_server_data_is_rejected() {
    let cases = [
        ("identity", "host", json!("-oProxyCommand=x")),
        ("identity", "user", json!("a b")),
        ("identity", "hostKeyFingerprint", json!("MD5:aa")),
        ("target", "remotePath", json!("relativa")),
        ("target", "composeFile", json!("../otro.yml")),
        ("registry", "keepVersions", json!(1)),
    ];
    for (section, field, bad) in cases {
        let mut value = example();
        value["environments"][0][section][field] = bad;
        assert!(has_errors(&validate(&spec(&value))), "{section}.{field} debería ser un error");
    }
}

#[test]
fn the_registry_password_must_be_declared() {
    let mut value = private();
    value["secrets"].as_array_mut().unwrap().pop();
    assert!(has_errors(&validate(&spec(&value))));
    assert!(!has_errors(&validate(&spec(&private()))));
}

#[test]
fn each_environment_has_its_own_image_tags() {
    let plan = deploy(&example()).unwrap();
    for script in [&stage(&plan, "publicar").steps[2].script, &stage(&plan, "desplegar").steps[1].script] {
        assert!(script.contains("VALI_TAG=\"$VALI_ENVIRONMENT-sha-$VALI_SHORT_SHA\""), "{script}");
    }
}

#[test]
fn an_interrupted_activation_is_remembered_and_the_server_is_locked() {
    let plan = deploy(&example()).unwrap();
    let activate = &stage(&plan, "desplegar").steps[1].script;
    let rollback = compile_rollback(&spec(&example()), "prod").unwrap();
    let rollback = &rollback.stages[0].steps[0].script;
    for script in [activate, rollback] {
        assert!(script.contains("$state/pending") && script.contains("flock -n"), "{script}");
    }
    assert!(rollback.contains("--pull never"), "volver atrás no descarga nada: {rollback}");
}
