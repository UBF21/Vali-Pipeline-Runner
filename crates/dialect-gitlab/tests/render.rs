#![allow(clippy::unwrap_used, clippy::panic)]

use serde_json::{Value, json};
use vali_core::ports::{DialectError, PipelineDialect, Rendered};
use vali_core::spec::PipelineSpec;
use vali_dialect_gitlab::GitlabCi;

const PIPELINE: &str = ".gitlab-ci.yml";

fn spec(stages: Value) -> Value {
    json!({ "schemaVersion": 1, "name": "demo", "tools": { "node": "24" },
        "triggers": [{ "event": "pullRequest", "branches": ["main"] }, { "event": "push", "branches": ["main", "dev"] }],
        "stages": stages })
}

fn render(value: &Value) -> Result<Rendered, DialectError> {
    GitlabCi.render(&PipelineSpec::from_json(&value.to_string()).unwrap())
}

fn file<'a>(rendered: &'a Rendered, path: &str) -> &'a str {
    let found = rendered.files.iter().find(|f| f.path == path);
    let paths: Vec<&str> = rendered.files.iter().map(|f| f.path.as_str()).collect();
    &found.unwrap_or_else(|| panic!("falta {path} en {paths:?}")).content
}

fn pipeline(stages: Value) -> String {
    file(&render(&spec(stages)).unwrap(), PIPELINE).to_owned()
}

/// Las líneas de un job, sin los demás.
fn job(pipeline: &str, name: &str) -> String {
    let start = pipeline.find(&format!("\n{name}:\n")).unwrap() + 1;
    let rest = &pipeline[start..];
    let end = rest.match_indices('\n').find(|(i, _)| rest[i + 1..].starts_with(|c: char| c != ' '));
    rest[..end.map_or(rest.len(), |(i, _)| i)].to_owned()
}

#[test]
fn each_stage_is_a_job_that_runs_the_committed_script() {
    let rendered = render(&spec(json!([
        { "name": "calidad", "steps": [{ "name": "Tests", "run": "bun test" }] },
        { "name": "build", "dependsOn": ["calidad"], "timeoutSeconds": 90, "history": "full", "steps": [{ "run": "make" }] }
    ])))
    .unwrap();
    let yaml = file(&rendered, PIPELINE);
    let build = job(yaml, "build");
    assert!(build.contains("job: 'calidad'") && build.contains("timeout: 2 minutes"), "{build}");
    assert!(build.contains("GIT_DEPTH: '0'") && build.contains("image: ubuntu:24.04"), "{build}");
    assert!(job(yaml, "calidad").contains("needs: []"));
    assert!(job(yaml, "calidad").contains("mise use -g -- 'node@24'"));
    assert!(job(yaml, "calidad").contains(".vali-pipeline/generated/calidad/01.sh"));
    assert!(file(&rendered, ".vali-pipeline/generated/calidad/01.sh").ends_with("bun test\n"));
    assert!(file(&rendered, ".vali-pipeline/generated/.gitattributes").contains("eol=lf"));
}

#[test]
fn the_switch_and_the_events_become_rules() {
    let yaml = pipeline(json!([
        { "name": "a", "steps": [{ "run": "true" }] },
        { "name": "solo-pr", "when": ["pullRequest"], "steps": [{ "run": "true" }] }
    ]));
    let a = job(&yaml, "a");
    assert!(a.contains(r#"'$CI_PROVIDER == "local"'"#) && a.contains("when: never"), "{a}");
    assert!(
        a.contains(r#"$CI_PIPELINE_SOURCE == "push" && ($CI_COMMIT_BRANCH == "main" || $CI_COMMIT_BRANCH == "dev")"#),
        "{a}"
    );
    let only = job(&yaml, "solo-pr");
    assert!(only.contains("merge_request_event") && !only.contains(r#"== "push""#), "{only}");
}

#[test]
fn report_mode_only_forgives_findings_and_stops_the_stage() {
    let yaml = pipeline(json!([{ "name": "a", "mode": "report", "steps": [{ "run": "x" }, { "run": "y" }] }]));
    let a = job(&yaml, "a");
    assert!(a.contains("-lt 125") && a.contains("if [ -z \"$vali_found\" ]"), "{a}");
    assert!(!a.contains("exit 0"), "saltaría los artefactos: {a}");
    assert!(!a.contains("allow_failure"), "ocultaría una herramienta que no arranca: {a}");
}

#[test]
fn without_fail_fast_every_step_runs_and_the_job_still_fails() {
    let yaml = pipeline(json!([{ "name": "a", "failFast": false, "steps": [{ "run": "x" }, { "run": "y" }] }]));
    let a = job(&yaml, "a");
    assert!(a.contains("vali_failed=1") && a.contains("exit \"$vali_failed\""), "{a}");
}

#[test]
fn custom_images_services_and_docker() {
    let rendered = render(&spec(json!([{ "name": "a", "image": "semgrep/semgrep:1", "docker": true,
        "services": [{ "name": "db", "image": "postgres:17", "ready": "pg_isready -h 127.0.0.1",
            "env": { "PASSWORD": { "value": "it's" } } }],
        "steps": [{ "run": "true", "workingDirectory": "web", "env": { "DB_URL": { "value": "http://db" } } }] }])))
    .unwrap();
    let a = job(file(&rendered, PIPELINE), "a");
    assert!(a.contains("name: 'semgrep/semgrep:1'") && a.contains("entrypoint: ['']"), "{a}");
    assert!(a.contains("alias: 'db'") && a.contains("PASSWORD: 'it''s'"), "{a}");
    assert!(a.contains("docker:29-dind") && a.contains("DOCKER_HOST"), "{a}");
    assert!(a.contains("cd 'web'") && a.contains("env 'DB_URL=http://db'") && !a.contains("mise"), "{a}");
}

#[test]
fn artifacts_travel_as_tar_archives() {
    let yaml = pipeline(json!([
        { "name": "a", "produces": [{ "name": "dist", "path": "web/dist" }], "steps": [{ "run": "true" }] },
        { "name": "medio", "dependsOn": ["a"], "steps": [{ "run": "true" }] },
        { "name": "b", "dependsOn": ["medio"], "consumes": ["dist"], "steps": [{ "run": "true" }] }
    ]));
    assert!(job(&yaml, "a").contains(".vali-artifacts/dist.tar") && job(&yaml, "a").contains("tar -cf"));
    let b = job(&yaml, "b");
    assert!(b.contains("job: 'a'") && b.contains("job: 'medio'") && b.contains("tar -xf"), "{b}");
}

#[test]
fn cloud_stages_are_omitted_and_reported() {
    let rendered = render(&spec(json!([
        { "name": "a", "steps": [{ "run": "true" }] },
        { "name": "desplegar", "when": ["push"], "access": "deploy", "steps": [{ "run": "true" }] }
    ])))
    .unwrap();
    assert!(!file(&rendered, PIPELINE).contains("desplegar"));
    assert_eq!(rendered.omitted[0].stage, "desplegar");
}

#[test]
fn what_gitlab_cannot_express_is_rejected() {
    let service = json!([{ "name": "db", "image": "postgres:17" }]);
    for stages in [
        json!([{ "name": "con.punto", "steps": [{ "run": "true" }] }]),
        json!([{ "name": "variables", "steps": [{ "run": "true" }] }]),
        json!([{ "name": "a", "steps": [{ "run": "true", "env": { "X": { "value": "a\nb" } } }] }]),
        json!([{ "name": "a", "tools": { "node": "$[[ x ]]" }, "steps": [{ "run": "true" }] }]),
        // Los servicios de GitLab responden por su nombre, no en localhost
        json!([{ "name": "a", "services": service, "steps": [{ "run": "curl localhost:5432" }] }]),
        json!([{ "name": "a", "services": service,
            "steps": [{ "run": "true", "env": { "DB": { "value": "127.0.0.1:5432" } } }] }]),
    ] {
        assert!(matches!(render(&spec(stages.clone())), Err(DialectError::Unsupported(_))), "{stages}");
    }
}

#[test]
fn a_branch_pattern_is_rejected() {
    let mut value = spec(json!([{ "name": "a", "steps": [{ "run": "true" }] }]));
    value["triggers"][1]["branches"] = json!(["release/*"]);
    assert!(matches!(render(&value), Err(DialectError::Unsupported(_))));
}

#[test]
fn a_step_that_cannot_start_is_not_forgiven() {
    let yaml =
        pipeline(json!([{ "name": "a", "mode": "report", "steps": [{ "run": "x", "workingDirectory": "web" }] }]));
    let a = job(&yaml, "a");
    let check = a.find("test -d 'web'").unwrap();
    assert!(a.find("test -f").unwrap() < check && check < a.find("|| {").unwrap(), "{a}");
}

#[test]
fn the_checkout_and_the_user_match_the_local_engine() {
    let yaml = pipeline(json!([{ "name": "a", "image": "alpine", "steps": [{ "run": "true" }] }]));
    let a = job(&yaml, "a");
    assert!(a.contains("GIT_DEPTH: '1'") && a.contains("user: '0'"), "{a}");
}

#[test]
fn service_texts_are_checked_too() {
    for service in [
        json!({ "name": "db", "image": "postgres:17", "env": { "KEY": { "value": "a\nb" } } }),
        json!({ "name": "db", "image": "postgres:$TAG" }),
    ] {
        let stages = json!([{ "name": "a", "services": [service], "steps": [{ "run": "true" }] }]);
        assert!(matches!(render(&spec(stages.clone())), Err(DialectError::Unsupported(_))), "{stages}");
    }
}
