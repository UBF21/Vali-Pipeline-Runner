#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vali_core::plan::{ExecutionPlan, PlanError, PlannedStage, compile};
use vali_core::spec::{Event, PipelineSpec};

fn example() -> Value {
    let path = format!("{}/../../docs/ejemplos/aws-ecs.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn plan(value: &Value, event: Event) -> Result<ExecutionPlan, PlanError> {
    compile(&PipelineSpec::from_json(&value.to_string()).unwrap(), event)
}

fn stage<'a>(plan: &'a ExecutionPlan, name: &str) -> &'a PlannedStage {
    plan.stages.iter().find(|s| s.name == name).unwrap()
}

fn omitted(plan: &ExecutionPlan) -> Vec<&str> {
    plan.omitted.iter().map(|o| o.stage.as_str()).collect()
}

#[test]
fn pull_request_runs_checks_and_reports_what_it_omits() {
    let plan = plan(&example(), Event::PullRequest).unwrap();
    let names: Vec<&str> = plan.stages.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["revision-estatica", "sast", "calidad", "integracion", "terraform", "imagen"]);
    assert_eq!(omitted(&plan), ["plan"], "necesita acceso a la nube");
}

#[test]
fn whatever_depends_on_an_omitted_stage_is_omitted_too() {
    let mut spec = example();
    let stages = spec["stages"].as_array_mut().unwrap();
    stages.push(
        json!({ "name": "resumen", "when": ["pullRequest"], "dependsOn": ["plan"], "steps": [{ "run": "true" }] }),
    );
    let plan = plan(&spec, Event::PullRequest).unwrap();
    assert_eq!(omitted(&plan), ["plan", "resumen"]);
}

#[test]
fn stage_tools_extend_the_root_ones() {
    let plan = plan(&example(), Event::PullRequest).unwrap();
    let tools = &stage(&plan, "revision-estatica").tools;
    assert_eq!(tools["node"], "24");
    assert_eq!(tools["gitleaks"], "8.30.1");
}

#[test]
fn a_custom_image_replaces_the_tools() {
    let plan = plan(&example(), Event::PullRequest).unwrap();
    let sast = stage(&plan, "sast");
    assert_eq!(sast.image.as_deref(), Some("semgrep/semgrep:1.182.1"));
    assert!(sast.tools.is_empty());
}

#[test]
fn actions_bring_the_tool_they_need_unless_declared() {
    let mut spec = example();
    let plan_default = plan(&spec, Event::PullRequest).unwrap();
    assert!(stage(&plan_default, "imagen").tools.contains_key("trivy"));
    assert!(stage(&plan_default, "terraform").tools.contains_key("terraform"));

    spec["tools"]["terraform"] = json!("1.11.0");
    let plan_declared = plan(&spec, Event::PullRequest).unwrap();
    assert_eq!(stage(&plan_declared, "terraform").tools["terraform"], "1.11.0");
}

#[test]
fn terraform_validates_every_environment() {
    let plan = plan(&example(), Event::PullRequest).unwrap();
    let script = &stage(&plan, "terraform").steps[0].script;
    assert!(script.contains("terraform fmt -check -recursive 'infra/terraform'"), "{script}");
    for dir in ["'infra/terraform/envs/dev'", "'infra/terraform/envs/prod'"] {
        assert!(script.contains(dir), "{script}");
    }
}

#[test]
fn spec_values_are_quoted_for_the_shell() {
    let mut spec = example();
    spec["images"][0]["dockerfile"] = json!("Docker'file; rm x");
    let plan = plan(&spec, Event::PullRequest).unwrap();
    let script = &stage(&plan, "imagen").steps[0].script;
    assert!(script.contains(r"'Docker'\''file; rm x'"), "{script}");
}

#[test]
fn secrets_and_variables_are_rejected_until_supported() {
    let mut spec = example();
    spec["stages"][1]["steps"][0]["env"] = json!({ "TOKEN": { "secret": "SMOKE_TOKEN" } });
    assert!(matches!(plan(&spec, Event::PullRequest), Err(PlanError::EnvNotSupported { .. })));
}

#[test]
fn an_event_without_stages_is_an_error() {
    assert!(matches!(plan(&example(), Event::Manual), Err(PlanError::NothingToRun)));
}

#[test]
fn consumed_artifacts_keep_the_producer_path() {
    let mut spec = example();
    spec["stages"][2]["produces"] = json!([{ "name": "dist", "path": "apps/web/dist" }]);
    spec["stages"][5]["dependsOn"] = json!(["calidad"]);
    spec["stages"][5]["consumes"] = json!(["dist"]);
    let plan = plan(&spec, Event::PullRequest).unwrap();
    assert_eq!(stage(&plan, "imagen").consumes[0].path, "apps/web/dist");
}

#[test]
fn starting_at_a_stage_keeps_what_follows_and_who_produces_what_it_consumes() {
    let mut spec = example();
    spec["stages"][2]["produces"] = json!([{ "name": "dist", "path": "dist" }]);
    spec["stages"][5]["consumes"] = json!(["dist"]);
    spec["stages"][5]["dependsOn"] = json!(["calidad"]);
    let mut planned = plan(&spec, Event::PullRequest).unwrap();
    let from = planned.stages.iter().find(|s| !s.consumes.is_empty()).unwrap().name.clone();
    planned.start_at(&from).unwrap();
    let names: Vec<&str> = planned.stages.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["calidad", from.as_str()]);
    assert!(omitted(&planned).contains(&"sast"));
    let known = |d: &String| names.contains(&d.as_str());
    assert!(planned.stages.iter().all(|s| s.depends_on.iter().all(known)));
    assert!(matches!(planned.start_at("nada"), Err(PlanError::UnknownStage(_))));
}

#[test]
fn terraform_validate_skips_the_environments_without_terraform() {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("../../../docs/ejemplos/aws-ecs.json")).unwrap();
    let vps: serde_json::Value = serde_json::from_str(include_str!("../../../docs/ejemplos/vps-ssh.json")).unwrap();
    let mut server = vps["environments"][0].clone();
    server["name"] = serde_json::json!("oficina");
    server["branch"] = serde_json::json!("oficina");
    value["environments"].as_array_mut().unwrap().push(server);
    let spec = vali_core::spec::PipelineSpec::from_json(&value.to_string()).unwrap();
    let plan = vali_core::plan::compile(&spec, vali_core::spec::Event::PullRequest).unwrap();
    let terraform = plan.stages.iter().find(|s| s.name == "terraform").unwrap();
    let script = &terraform.steps[0].script;
    assert!(script.contains("envs/dev") && !script.contains("oficina"), "{script}");
}
