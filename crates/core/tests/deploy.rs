#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vali_core::plan::{ExecutionPlan, PlanError, PlannedStage, compile_deploy, compile_rollback};
use vali_core::spec::{Access, Event, PipelineSpec};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../docs/ejemplos/aws-ecs.json")).unwrap()
}

fn spec(value: &Value) -> PipelineSpec {
    PipelineSpec::from_json(&value.to_string()).unwrap()
}

fn deploy(value: &Value, environment: &str) -> Result<ExecutionPlan, PlanError> {
    compile_deploy(&spec(value), environment)
}

fn stage<'a>(plan: &'a ExecutionPlan, name: &str) -> &'a PlannedStage {
    plan.stages.iter().find(|s| s.name == name).unwrap()
}

#[test]
fn a_deploy_runs_the_checks_and_the_stages_with_access() {
    let plan = deploy(&example(), "dev").unwrap();
    assert_eq!(plan.event, Event::Push);
    assert!(plan.omitted.is_empty());
    for name in ["calidad", "publicar", "infra", "desplegar"] {
        stage(&plan, name);
    }
    assert_eq!(stage(&plan, "desplegar").access, Access::Deploy);
}

#[test]
fn the_environment_reaches_the_scripts_as_variables() {
    let deployment = deploy(&example(), "prod").unwrap().deployment.unwrap();
    assert_eq!(deployment.environment.name, "prod");
    let variable = |name: &str| deployment.variables.get(name).map(String::as_str);
    assert_eq!(variable("VALI_ENVIRONMENT"), Some("prod"));
    assert_eq!(variable("VALI_AWS_REGION"), Some("us-east-1"));
    assert_eq!(variable("VALI_AWS_ACCOUNT"), Some("222222222222"));
    assert_eq!(variable("VALI_ECR_REPOSITORY"), Some("api-ejemplo"));
    assert_eq!(variable("VALI_ECS_CLUSTER"), Some("prod"));
    assert_eq!(variable("VALI_ECS_SERVICE"), Some("api-ejemplo"));
}

#[test]
fn variables_are_resolved_and_secrets_are_only_named() {
    let plan = deploy(&example(), "dev").unwrap();
    let steps = &stage(&plan, "desplegar").steps;
    assert_eq!(steps[2].secrets["SMOKE_TOKEN"], "SMOKE_TOKEN");
    assert!(!steps[2].env.contains_key("SMOKE_TOKEN"), "el valor no está en el plan");
    assert_eq!(steps[2].env["URL"], "https://api.dev.example.com/health");
}

#[test]
fn each_cloud_action_brings_its_tools() {
    let plan = deploy(&example(), "dev").unwrap();
    assert!(stage(&plan, "publicar").tools.contains_key("aws-cli"));
    assert!(stage(&plan, "desplegar").tools.contains_key("aws-cli"));
    assert!(stage(&plan, "infra").tools.contains_key("terraform"));
}

#[test]
fn publishing_does_not_push_twice_the_same_commit() {
    let plan = deploy(&example(), "dev").unwrap();
    let script = &stage(&plan, "publicar").steps[2].script;
    assert!(script.find("describe-images").unwrap() < script.find("docker push").unwrap(), "{script}");
    assert!(script.contains("--password-stdin"), "la contraseña no va en los argumentos");
}

#[test]
fn a_deploy_checks_that_the_new_revision_stayed() {
    let plan = deploy(&example(), "dev").unwrap();
    let script = &stage(&plan, "desplegar").steps[1].script;
    for needed in ["register-task-definition", "vali:previous", "services-stable", "rolloutState"] {
        assert!(script.contains(needed), "falta {needed}: {script}");
    }
}

#[test]
fn terraform_apply_refuses_to_destroy_and_applies_the_reviewed_plan() {
    let plan = deploy(&example(), "dev").unwrap();
    let script = &stage(&plan, "infra").steps[0].script;
    assert!(script.contains("infra/terraform/envs/") && script.contains("\"delete\""), "{script}");
    assert!(script.contains("terraform apply -input=false \"$plan\""), "{script}");
}

#[test]
fn rolling_back_is_one_stage_with_deploy_access() {
    let plan = compile_rollback(&spec(&example()), "dev").unwrap();
    assert_eq!(plan.stages.len(), 1);
    assert_eq!(plan.stages[0].access, Access::Deploy);
    assert!(plan.stages[0].tools.contains_key("aws-cli"));
    assert!(plan.stages[0].steps[0].script.contains("vali:previous"));
}

#[test]
fn an_environment_that_cannot_deploy_is_refused() {
    let error = |value: &Value, name: &str| deploy(value, name).unwrap_err().to_string();
    assert!(error(&example(), "qa").contains("qa"));
    let mut disabled = example();
    disabled["environments"][0]["deployEnabled"] = json!(false);
    assert!(error(&disabled, "dev").contains("deployEnabled"));
}

#[test]
fn azure_is_not_supported_yet() {
    let text = include_str!("../../../docs/ejemplos/azure-container-app.json");
    let azure: Value = serde_json::from_str(text).unwrap();
    let name = azure["environments"][0]["name"].as_str().unwrap().to_owned();
    assert!(deploy(&azure, &name).unwrap_err().to_string().contains("0.6"));
}

#[test]
fn nothing_is_written_before_every_check_passes() {
    let mut value = example();
    for stage in value["stages"].as_array_mut().unwrap() {
        if stage["name"] == "publicar" {
            stage.as_object_mut().unwrap().remove("dependsOn");
        }
    }
    let plan = deploy(&value, "dev").unwrap();
    let publish = &stage(&plan, "publicar").depends_on;
    for check in plan.stages.iter().filter(|s| s.access == Access::None) {
        assert!(publish.contains(&check.name), "falta {}: {publish:?}", check.name);
    }
}

#[test]
fn values_that_would_be_dropped_are_an_error() {
    let secret = json!({ "T": { "secret": "SMOKE_TOKEN" } });
    let mut without_access = example();
    without_access["stages"][2]["steps"][1]["env"] = secret.clone();
    assert!(deploy(&without_access, "dev").is_err(), "un stage sin acceso no recibe secretos");
    let mut migration = example();
    let last = migration["stages"].as_array().unwrap().len() - 1;
    migration["stages"][last]["steps"][0]["env"] = secret;
    assert!(deploy(&migration, "dev").unwrap_err().to_string().contains("task definition"));
}

#[test]
fn a_rollback_skips_revisions_that_never_worked() {
    let deploy = deploy(&example(), "dev").unwrap();
    let script = &stage(&deploy, "desplegar").steps[1].script;
    assert!(script.contains("vali:healthy") && script.contains("rolloutState"), "{script}");
    let rollback = compile_rollback(&spec(&example()), "dev").unwrap();
    assert!(rollback.stages[0].steps[0].script.contains("no se completó"));
}

#[test]
fn terraform_apply_inspects_a_plan_it_could_read_and_a_remote_state() {
    let plan = deploy(&example(), "dev").unwrap();
    let script = &stage(&plan, "infra").steps[0].script;
    assert!(script.contains("show -json \"$plan\" >\"$shown\""), "{script}");
    assert!(script.contains(".terraform/terraform.tfstate"), "{script}");
}

#[test]
fn the_migration_revision_is_not_taken_for_a_failed_deploy() {
    let plan = deploy(&example(), "dev").unwrap();
    let script = &stage(&plan, "desplegar").steps[0].script;
    // Sin etiqueta: una migración fallida no debe impedir el rollback de lo que está corriendo
    assert!(script.contains("previous=\nnew=$(register)"), "{script}");
}
