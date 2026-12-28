#![allow(clippy::unwrap_used, clippy::panic)]

use serde_json::{Value, json};
use vali_core::plan::{ExecutionPlan, PlanError, compile_deploy, compile_rollback};
use vali_core::spec::PipelineSpec;
use vali_core::validate::{Rule, validate};

fn example() -> Value {
    serde_json::from_str(include_str!("../../../docs/ejemplos/azure-container-app.json")).unwrap()
}

fn parse(value: &Value) -> PipelineSpec {
    PipelineSpec::from_json(&value.to_string()).unwrap()
}

/// El ejemplo sin los stages de Terraform, que contra Azure no corren en local.
fn deployable() -> Value {
    let mut value = example();
    value["stages"] = json!([
        { "name": "publicar", "when": ["push"], "access": "deploy", "docker": true, "steps": [
            { "action": "BuildImage", "params": { "image": "api" } },
            { "action": "PublishImage", "params": { "image": "api" } } ] },
        { "name": "desplegar", "when": ["push"], "access": "deploy", "dependsOn": ["publicar"], "steps": [
            { "action": "RunMigrations", "params": { "image": "api", "command": "bun run migrate" } },
            { "action": "DeployApp", "params": { "image": "api" } } ] }
    ]);
    value["secrets"] = json!([]);
    value["environments"][0]["target"]["migrationJob"] = json!("api-migrate");
    value
}

fn script(plan: &ExecutionPlan, stage: &str, step: usize) -> String {
    plan.stages.iter().find(|s| s.name == stage).unwrap().steps[step].script.clone()
}

#[test]
fn deploys_with_the_api_and_no_extra_tools() {
    let plan = compile_deploy(&parse(&deployable()), "prod").unwrap();
    let variables = &plan.deployment.as_ref().unwrap().variables;
    assert_eq!(variables["VALI_ACR_SERVER"], "acrejemplo.azurecr.io");
    assert_eq!(variables["VALI_AZURE_APP"], "api-ejemplo");
    assert_eq!(variables["VALI_AZURE_JOB"], "api-migrate");
    assert!(script(&plan, "publicar", 1).contains("--password-stdin"));
    let deploy = script(&plan, "desplegar", 1);
    assert!(deploy.contains("containerApps/$VALI_AZURE_APP") && !deploy.contains("aws "), "{deploy}");
    assert!(script(&plan, "desplegar", 0).contains("jobs/$VALI_AZURE_JOB/start"));
    assert!(plan.stages.iter().all(|s| !s.tools.contains_key("aws-cli")));
}

#[test]
fn rolls_back_without_tools() {
    let plan = compile_rollback(&parse(&deployable()), "prod").unwrap();
    assert!(plan.stages[0].tools.is_empty() && plan.stages[0].steps[0].script.contains("vali-previous"));
}

#[test]
fn the_token_never_travels_as_an_argument() {
    let plan = compile_deploy(&parse(&deployable()), "prod").unwrap();
    let deploy = script(&plan, "desplegar", 1);
    assert!(deploy.contains("curl --config -"), "{deploy}");
    assert!(!deploy.contains("-H \"Authorization"), "{deploy}");
}

#[test]
fn what_azure_cannot_do_yet_says_so() {
    let mut value = deployable();
    value["environments"][0]["target"].as_object_mut().unwrap().remove("migrationJob");
    assert!(matches!(compile_deploy(&parse(&value), "prod"), Err(PlanError::InvalidStage { .. })));

    let mut value = deployable();
    value["infra"] = example()["infra"].clone();
    value["stages"][1]["steps"] = json!([{ "action": "TerraformApply" }]);
    let error = compile_deploy(&parse(&value), "prod").unwrap_err().to_string();
    assert!(error.contains("Terraform"), "{error}");
}

#[test]
fn names_that_end_up_in_a_url_are_checked() {
    for (pointer, bad) in [
        ("/environments/0/target/app", "api?x=1"),
        ("/environments/0/target/resourceGroup", "rg/../otro"),
        ("/environments/0/registry/name", "evil.example.com/a"),
        ("/environments/0/identity/subscriptionId", "a b"),
    ] {
        let mut value = deployable();
        *value.pointer_mut(pointer).unwrap() = json!(bad);
        assert!(validate(&parse(&value)).iter().any(|f| f.rule == Rule::V19), "{pointer}={bad}");
    }
    assert!(validate(&parse(&deployable())).iter().all(|f| f.rule != Rule::V19));
}

/// Para `pruebas/probar-azure.sh`: deja los scripts en `VALI_DUMP`.
#[test]
#[ignore = "solo lo usa pruebas/probar-azure.sh"]
fn dump_scripts() {
    let Some(dir) = std::env::var_os("VALI_DUMP").map(std::path::PathBuf::from) else { return };
    let spec = parse(&deployable());
    let deploy = compile_deploy(&spec, "prod").unwrap();
    std::fs::write(dir.join("migrate.sh"), script(&deploy, "desplegar", 0)).unwrap();
    std::fs::write(dir.join("deploy.sh"), script(&deploy, "desplegar", 1)).unwrap();
    let rollback = compile_rollback(&spec, "prod").unwrap();
    std::fs::write(dir.join("rollback.sh"), &rollback.stages[0].steps[0].script).unwrap();
}
