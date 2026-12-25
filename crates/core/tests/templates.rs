#![allow(clippy::unwrap_used)]

use serde_json::Value;
use vali_core::spec::PipelineSpec;
use vali_core::templates::{DotnetFacts, NodeFacts, PackageManager, RepoFacts, Template, propose, spec_json};
use vali_core::validate::validate;

fn node(scripts: &[&str]) -> RepoFacts {
    let node = NodeFacts {
        manager: PackageManager::Npm,
        manager_version: None,
        node_version: "24".into(),
        scripts: scripts.iter().map(|s| (*s).to_owned()).collect(),
        has_tests: true,
        has_tsconfig: false,
        tsconfig_references: false,
        has_lockfile: true,
        auditable: true,
    };
    RepoFacts { name: "demo".into(), branch: "main".into(), node: Some(node), ..RepoFacts::default() }
}

fn names(templates: &[Template]) -> Vec<&str> {
    templates.iter().map(|t| t.name).collect()
}

fn steps(facts: &RepoFacts, template: &str) -> String {
    let proposal = propose(facts);
    let found = proposal.templates.iter().find(|t| t.name == template).unwrap();
    found.stage.to_string()
}

fn omitted(facts: &RepoFacts) -> String {
    propose(facts).omitted.join("\n")
}

#[track_caller]
fn assert_valid(facts: &RepoFacts) -> Value {
    let json = spec_json(facts, &propose(facts).templates);
    let spec = PipelineSpec::from_json(&json.to_string()).unwrap();
    assert_eq!(validate(&spec), vec![], "{json:#}");
    json
}

#[test]
fn an_empty_repo_only_looks_for_secrets() {
    let facts = RepoFacts { name: "vacio".into(), branch: "main".into(), ..RepoFacts::default() };
    assert_eq!(names(&propose(&facts).templates), ["secretos"]);
    assert_valid(&facts);
}

#[test]
fn a_node_repo_gets_only_what_it_already_has() {
    let facts = node(&["test", "lint"]);
    assert_eq!(names(&propose(&facts).templates), ["secretos", "revision-estatica", "sast", "calidad-node"]);
    let calidad = steps(&facts, "calidad-node");
    assert!(calidad.contains("npm run lint") && calidad.contains("npm test"), "{calidad}");
    assert!(!calidad.contains("build") && !calidad.contains("typecheck"), "{calidad}");
    assert!(omitted(&facts).contains("Build"), "lo omitido se informa");
    assert_valid(&facts);
}

#[test]
fn without_test_files_there_is_no_test_step() {
    let mut facts = node(&["test", "build"]);
    facts.node.as_mut().unwrap().has_tests = false;
    assert!(!steps(&facts, "calidad-node").contains("npm test"));
    assert!(omitted(&facts).contains("Tests"));
}

#[test]
fn integration_tests_are_reported_not_guessed() {
    let facts = node(&["test", "test:int"]);
    assert!(!steps(&facts, "calidad-node").contains("test:int"));
    assert!(omitted(&facts).contains("test:int"));
}

#[test]
fn files_add_their_own_checks() {
    let facts = RepoFacts {
        dockerfile: true,
        shell_scripts: true,
        workflows: true,
        terraform_dirs: vec!["infra".into()],
        ..node(&["test"])
    };
    let review = steps(&facts, "revision-estatica");
    for tool in ["osv-scanner", "hadolint", "shellcheck", "actionlint", "trivy config"] {
        assert!(review.contains(tool), "falta {tool}: {review}");
    }
    assert!(names(&propose(&facts).templates).contains(&"imagen"));
    assert!(names(&propose(&facts).templates).contains(&"terraform"));
    assert_valid(&facts);
}

#[test]
fn a_dotnet_repo_tests_only_with_a_test_project() {
    let dotnet = DotnetFacts { version: "10".into(), ..DotnetFacts::default() };
    let mut facts =
        RepoFacts { name: "api".into(), branch: "main".into(), dotnet: Some(dotnet), ..RepoFacts::default() };
    assert!(!steps(&facts, "calidad-dotnet").contains("dotnet test"));
    facts.dotnet.as_mut().unwrap().has_tests = true;
    assert!(steps(&facts, "calidad-dotnet").contains("dotnet test"));
    assert_eq!(assert_valid(&facts)["tools"]["dotnet"], "10");
}
