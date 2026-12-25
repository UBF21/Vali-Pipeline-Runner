#![allow(clippy::unwrap_used, clippy::panic)]

use serde_json::{Value, json};
use vali_core::ports::{DialectError, PipelineDialect, Rendered};
use vali_core::spec::PipelineSpec;
use vali_dialect_github::GithubActions;

const WORKFLOW: &str = ".github/workflows/vali-pipeline.yml";

fn spec(stages: Value) -> Value {
    json!({ "schemaVersion": 1, "name": "demo", "tools": { "node": "24" },
        "triggers": [{ "event": "pullRequest", "branches": ["main"] }, { "event": "push", "branches": ["main"] }],
        "stages": stages })
}

fn render(value: &Value) -> Result<Rendered, DialectError> {
    GithubActions.render(&PipelineSpec::from_json(&value.to_string()).unwrap())
}

fn file<'a>(rendered: &'a Rendered, path: &str) -> &'a str {
    let found = rendered.files.iter().find(|f| f.path == path);
    let paths: Vec<&str> = rendered.files.iter().map(|f| f.path.as_str()).collect();
    &found.unwrap_or_else(|| panic!("falta {path} en {paths:?}")).content
}

fn workflow(stages: Value) -> String {
    file(&render(&spec(stages)).unwrap(), WORKFLOW).to_owned()
}

/// Las líneas de un job, sin los demás.
fn job(workflow: &str, name: &str) -> String {
    let start = workflow.find(&format!("\n  {name}:\n")).unwrap() + 1;
    let rest = &workflow[start..];
    let end = rest.match_indices("\n  ").find(|(i, _)| !rest[i + 3..].starts_with(' ')).map_or(rest.len(), |(i, _)| i);
    rest[..end].to_owned()
}

#[test]
fn each_stage_is_a_job_that_runs_the_committed_script() {
    let rendered = render(&spec(json!([
        { "name": "calidad", "steps": [{ "name": "Tests", "run": "bun test" }] },
        { "name": "build", "dependsOn": ["calidad"], "timeoutSeconds": 90, "history": "full", "steps": [{ "run": "make" }] }
    ])))
    .unwrap();
    let yaml = file(&rendered, WORKFLOW);
    let build = job(yaml, "build");
    assert!(build.contains("needs: [calidad]") && build.contains("timeout-minutes: 2"), "{build}");
    assert!(build.contains("fetch-depth: 0") && build.contains("pull_request.head.sha"), "{build}");
    assert!(build.contains("if: ${{ vars.CI_PROVIDER != 'local' }}"), "{build}");
    assert!(job(yaml, "calidad").contains("mise use -g -- 'node@24'"));
    assert!(job(yaml, "calidad").contains(".vali-pipeline/generated/calidad/01.sh"));
    assert!(file(&rendered, ".vali-pipeline/generated/calidad/01.sh").ends_with("bun test\n"));
}

#[test]
fn the_gate_job_needs_every_stage() {
    let yaml =
        workflow(json!([{ "name": "a", "steps": [{ "run": "true" }] }, { "name": "b", "steps": [{ "run": "true" }] }]));
    let gate = job(&yaml, "ci-ok");
    assert!(gate.contains("needs: [a, b]") && gate.contains("always()"), "{gate}");
    assert!(gate.contains("failure") && gate.contains("cancelled"), "{gate}");
}

#[test]
fn a_stage_limited_to_one_event_says_so() {
    let yaml = workflow(json!([{ "name": "solo-pr", "when": ["pullRequest"], "steps": [{ "run": "true" }] }]));
    assert!(job(&yaml, "solo-pr").contains("github.event_name == 'pull_request'"));
}

#[test]
fn report_mode_only_forgives_findings() {
    let yaml = workflow(json!([{ "name": "a", "mode": "report", "steps": [{ "run": "x" }, { "run": "y" }] }]));
    let a = job(&yaml, "a");
    assert!(a.contains("-lt 125") && a.contains("env.VALI_FOUND != '1'"), "{a}");
    assert!(!a.contains("continue-on-error"), "ocultaría una herramienta que no arranca: {a}");
}

#[test]
fn without_fail_fast_every_step_runs() {
    let yaml = workflow(json!([{ "name": "a", "failFast": false, "steps": [{ "run": "x" }, { "run": "y" }] }]));
    assert!(job(&yaml, "a").contains("!cancelled() && steps.setup.outcome == 'success'"));
}

#[test]
fn custom_images_and_services_behave_as_in_local() {
    let rendered = render(&spec(json!([{ "name": "a", "image": "semgrep/semgrep:1",
        "services": [{ "name": "db", "image": "postgres:17", "ready": "pg_isready",
            "env": { "PASSWORD": { "value": "it's" } } }],
        "steps": [{ "run": "true", "env": { "TOKEN_URL": { "value": "http://db" } } }] }])))
    .unwrap();
    let a = job(file(&rendered, WORKFLOW), "a");
    assert!(a.contains("docker exec") && a.contains("--network host"), "{a}");
    assert!(a.contains("TOKEN_URL: 'http://db'") && !a.contains("mise"), "{a}");
    let services = file(&rendered, ".vali-pipeline/generated/a/services.sh");
    assert!(services.contains(r"'PASSWORD=it'\''s'") && services.contains("127.0.0.1 db"), "{services}");
}

#[test]
fn artifacts_travel_as_tar_archives() {
    let yaml = workflow(json!([
        { "name": "a", "produces": [{ "name": "dist", "path": "web/dist" }], "steps": [{ "run": "true" }] },
        { "name": "b", "dependsOn": ["a"], "consumes": ["dist"], "steps": [{ "run": "true" }] }
    ]));
    assert!(job(&yaml, "a").contains("upload-artifact") && job(&yaml, "a").contains("tar -cf"));
    assert!(job(&yaml, "b").contains("download-artifact") && job(&yaml, "b").contains("tar -xf"));
}

#[test]
fn cloud_stages_are_omitted_and_reported() {
    let rendered = render(&spec(json!([
        { "name": "a", "steps": [{ "run": "true" }] },
        { "name": "desplegar", "when": ["push"], "access": "deploy", "steps": [{ "run": "true" }] }
    ])))
    .unwrap();
    assert!(!file(&rendered, WORKFLOW).contains("desplegar"));
    assert_eq!(rendered.omitted[0].stage, "desplegar");
}

#[test]
fn what_github_cannot_express_is_rejected() {
    for stages in [
        json!([{ "name": "con.punto", "steps": [{ "run": "true" }] }]),
        json!([{ "name": "ci-ok", "steps": [{ "run": "true" }] }]),
        json!([{ "name": "a", "steps": [{ "run": "true", "env": { "X": { "value": "${{ secrets.Y }}" } } }] }]),
    ] {
        assert!(matches!(render(&spec(stages.clone())), Err(DialectError::Unsupported(_))), "{stages}");
    }
}

#[test]
fn report_mode_checks_the_preconditions_outside_the_forgiveness() {
    let yaml =
        workflow(json!([{ "name": "a", "mode": "report", "steps": [{ "run": "x", "workingDirectory": "web" }] }]));
    let a = job(&yaml, "a");
    assert!(a.contains("test -f") && a.contains("cd 'web'\n") && !a.contains("cd 'web' &&"), "{a}");
}

#[test]
fn tools_of_the_repo_never_override_the_spec_and_git_credentials_are_not_left() {
    let a = job(&workflow(json!([{ "name": "a", "steps": [{ "run": "true" }] }])), "a");
    assert!(
        a.contains("MISE_IGNORED_CONFIG_PATHS=$GITHUB_WORKSPACE") && a.contains("persist-credentials: false"),
        "{a}"
    );
}

#[test]
fn a_stage_limited_to_two_events_does_not_run_on_manual() {
    let mut value = spec(json!([{ "name": "a", "when": ["pullRequest", "push"], "steps": [{ "run": "true" }] }]));
    value["triggers"].as_array_mut().unwrap().push(json!({ "event": "manual" }));
    let yaml = file(&render(&value).unwrap(), WORKFLOW).to_owned();
    assert!(job(&yaml, "a").contains("github.event_name == 'push'"), "{yaml}");
    assert!(job(&yaml, "ci-ok").contains("!contains(needs.*.result, 'success')"), "{yaml}");
}

#[test]
fn expressions_and_images_with_docker_are_rejected_everywhere() {
    for stages in [
        json!([{ "name": "a", "steps": [{ "run": "true", "workingDirectory": "x${{ github.head_ref }}" }] }]),
        json!([{ "name": "a", "tools": { "node": "${{ x }}" }, "steps": [{ "run": "true" }] }]),
        json!([{ "name": "a", "produces": [{ "name": "d", "path": "a\nb" }], "steps": [{ "run": "true" }] }]),
        json!([{ "name": "a", "image": "alpine", "docker": true, "steps": [{ "run": "true" }] }]),
    ] {
        assert!(matches!(render(&spec(stages.clone())), Err(DialectError::Unsupported(_))), "{stages}");
    }
}
