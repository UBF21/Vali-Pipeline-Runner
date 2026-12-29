#![allow(clippy::unwrap_used)]

//! Un caso que rompe cada regla, partiendo de un spec válido.

use serde_json::{Value, json};
use vali_core::spec::PipelineSpec;
use vali_core::validate::{Level, Rule, validate};

fn example(name: &str) -> Value {
    let path = format!("{}/../../docs/ejemplos/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn rules(value: &Value) -> Vec<Rule> {
    let spec = PipelineSpec::from_json(&value.to_string()).unwrap();
    validate(&spec).into_iter().map(|f| f.rule).collect()
}

fn stage<'a>(spec: &'a mut Value, name: &str) -> &'a mut Value {
    let stages = spec["stages"].as_array_mut().unwrap();
    stages.iter_mut().find(|s| s["name"] == name).unwrap()
}

fn remove(value: &mut Value, key: &str) {
    value.as_object_mut().unwrap().remove(key);
}

#[track_caller]
fn assert_breaks(rule: Rule, change: impl FnOnce(&mut Value)) {
    let mut spec = example("aws-ecs.json");
    change(&mut spec);
    let found = rules(&spec);
    assert!(found.contains(&rule), "esperaba {rule:?}, hubo {found:?}");
}

#[test]
fn examples_are_valid() {
    for name in ["aws-ecs.json", "vps-ssh.json", "azure-container-app.json"] {
        assert_eq!(rules(&example(name)), vec![], "{name}");
    }
}

#[test]
fn unknown_fields_and_versions_are_rejected() {
    let mut spec = example("aws-ecs.json");
    spec["stages"][0]["dependOn"] = json!([]);
    assert!(PipelineSpec::from_json(&spec.to_string()).is_err());

    let mut spec = example("aws-ecs.json");
    spec["schemaVersion"] = json!(2);
    assert!(PipelineSpec::from_json(&spec.to_string()).is_err());
}

#[test]
fn v01_duplicate_names() {
    assert_breaks(Rule::V01, |s| s["stages"][1]["name"] = json!("calidad"));
}

#[test]
fn v02_cycles_and_missing_dependencies() {
    assert_breaks(Rule::V02, |s| stage(s, "sast")["dependsOn"] = json!(["desplegar"]));
    assert_breaks(Rule::V02, |s| stage(s, "sast")["dependsOn"] = json!(["no-existe"]));
    assert_breaks(Rule::V02, |s| stage(s, "sast")["dependsOn"] = json!(["sast"]));
}

#[test]
fn v03_dependency_absent_in_an_event() {
    assert_breaks(Rule::V03, |s| stage(s, "desplegar")["dependsOn"] = json!(["imagen"]));
}

#[test]
fn v04_undeclared_secret() {
    assert_breaks(Rule::V04, |s| s["secrets"] = json!([]));
}

#[test]
fn v05_unused_secret_is_a_warning() {
    let mut value = example("aws-ecs.json");
    remove(&mut stage(&mut value, "desplegar")["steps"][2]["env"], "SMOKE_TOKEN");
    let spec = PipelineSpec::from_json(&value.to_string()).unwrap();
    let findings = validate(&spec);
    assert_eq!(findings.len(), 1);
    assert_eq!((findings[0].rule, findings[0].level), (Rule::V05, Level::Warning));
}

#[test]
fn v06_variable_missing_in_an_environment() {
    assert_breaks(Rule::V06, |s| s["environments"][0]["variables"] = json!({}));
}

#[test]
fn v07_a_branch_cannot_look_like_a_git_option_or_refspec() {
    for branch in ["--upload-pack=calc", "-q", "main:otra"] {
        assert_breaks(Rule::V07, |s| {
            s["environments"][0]["branch"] = json!(branch);
            s["triggers"][1]["branches"] = json!([branch, "main"]);
        });
    }
}

#[test]
fn v07_environment_branches() {
    assert_breaks(Rule::V07, |s| s["triggers"][1]["branches"] = json!(["main"]));
    assert_breaks(Rule::V07, |s| s["environments"][0]["branch"] = json!("main"));
}

#[test]
fn v08_action_without_access() {
    assert_breaks(Rule::V08, |s| remove(stage(s, "desplegar"), "access"));
}

#[test]
fn v09_deploy_in_pull_request() {
    assert_breaks(Rule::V09, |s| remove(stage(s, "desplegar"), "when"));
}

#[test]
fn v10_incompatible_platforms() {
    assert_breaks(Rule::V10, |s| {
        s["environments"][0]["registry"] = json!({ "kind": "acr", "name": "a", "repository": "b" });
    });
}

#[test]
fn v11_vpn_requires_local_runner() {
    let mut spec = example("vps-ssh.json");
    remove(stage(&mut spec, "desplegar"), "runner");
    assert!(rules(&spec).contains(&Rule::V11));
}

#[test]
fn v12_artifacts_come_from_a_dependency() {
    assert_breaks(Rule::V12, |s| stage(s, "sast")["consumes"] = json!(["dist"]));

    let mut spec = example("aws-ecs.json");
    stage(&mut spec, "calidad")["produces"] = json!([{ "name": "dist", "path": "dist" }]);
    stage(&mut spec, "desplegar")["consumes"] = json!(["dist"]);
    assert_eq!(rules(&spec), vec![], "vale una dependencia indirecta");
}

#[test]
fn v14_apply_with_local_state() {
    assert_breaks(Rule::V14, |s| s["infra"]["state"]["kind"] = json!("local"));
    assert_breaks(Rule::V14, |s| remove(s, "infra"));
}

#[test]
fn v15_image_actions() {
    assert_breaks(Rule::V15, |s| s["images"][0]["name"] = json!("otra"));
    assert_breaks(Rule::V15, |s| remove(stage(s, "imagen"), "docker"));
}

#[test]
fn v17_report_mode_only_for_checks() {
    assert_breaks(Rule::V17, |s| stage(s, "desplegar")["mode"] = json!("report"));
}

#[test]
fn v18_step_is_run_or_action() {
    assert_breaks(Rule::V18, |s| stage(s, "calidad")["steps"][0] = json!({ "name": "vacío" }));
    assert_breaks(Rule::V18, |s| stage(s, "calidad")["steps"][0]["run"] = json!("echo dos cosas"));
}

#[test]
fn v19_names_and_paths() {
    assert_breaks(Rule::V19, |s| stage(s, "sast")["name"] = json!("con espacio"));
    assert_breaks(Rule::V19, |s| stage(s, "sast")["steps"][0]["workingDirectory"] = json!("../fuera"));
    assert_breaks(Rule::V19, |s| s["images"][0]["context"] = json!("/etc"));
    assert_breaks(Rule::V19, |s| s["tools"] = json!({ "--help": "1" }));
    // Acaban como claves del YAML que escriben los dialectos
    assert_breaks(Rule::V19, |s| {
        stage(s, "calidad")["services"] =
            json!([{ "name": "db", "image": "postgres:17", "env": { "A: x\n#": { "value": "1" } } }]);
    });
}

#[test]
fn v01_two_stages_cannot_produce_the_same_artifact() {
    assert_breaks(Rule::V01, |s| {
        stage(s, "calidad")["produces"] = json!([{ "name": "dist", "path": "dist" }]);
        stage(s, "sast")["produces"] = json!([{ "name": "dist", "path": "dist" }]);
    });
}

#[test]
fn v18_a_blank_command_does_nothing() {
    assert_breaks(Rule::V18, |s| stage(s, "calidad")["steps"][1]["run"] = json!("  "));
}

#[test]
fn v17_a_stage_that_writes_stops_at_the_first_failure() {
    let mut spec: serde_json::Value =
        serde_json::from_str(include_str!("../../../docs/ejemplos/aws-ecs.json")).unwrap();
    let last = spec["stages"].as_array().unwrap().len() - 1;
    spec["stages"][last]["failFast"] = serde_json::json!(false);
    let spec = vali_core::spec::PipelineSpec::from_json(&spec.to_string()).unwrap();
    let found = vali_core::validate::validate(&spec);
    assert!(found.iter().any(|f| f.to_string().contains("failFast")), "{found:?}");
}
