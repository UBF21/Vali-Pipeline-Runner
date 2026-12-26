#![allow(clippy::unwrap_used, clippy::panic)]

use serde_json::{Value, json};
use vali_core::ports::RenderedFile;
use vali_core::spec::PipelineSpec;
use vali_provider_aws::scaffold::{Options, scaffold};

fn spec() -> Value {
    serde_json::from_str(include_str!("../../../docs/ejemplos/aws-ecs.json")).unwrap()
}

fn options() -> Options {
    Options { port: 3000, health_path: "/health".into(), allowed_cidr: None }
}

fn render(value: &Value, options: &Options) -> Result<Vec<RenderedFile>, String> {
    scaffold(&PipelineSpec::from_json(&value.to_string()).unwrap(), options).map_err(|e| e.to_string())
}

fn file<'a>(files: &'a [RenderedFile], path: &str) -> &'a str {
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    &files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("falta {path} en {paths:?}")).content
}

#[test]
fn writes_a_module_and_one_folder_per_environment_and_account() {
    let files = render(&spec(), &options()).unwrap();
    assert!(file(&files, "infra/terraform/modules/vali-service/main.tf").contains("aws_ecs_service"));
    let dev = file(&files, "infra/terraform/envs/dev/main.tf");
    assert!(dev.contains(r#"source = "../../modules/vali-service""#), "{dev}");
    assert!(dev.contains(r#"bucket       = "api-ejemplo-tfstate-111111111111""#), "{dev}");
    assert!(dev.contains(r#"allowed_account_ids = ["111111111111"]"#) && dev.contains("use_lockfile = true"), "{dev}");
    assert!(dev.contains(r#"cluster       = "dev""#) && dev.contains(r#"repository    = "api-ejemplo""#), "{dev}");
    assert!(dev.contains(r#"name          = "api-ejemplo-dev""#), "{dev}");
    assert!(file(&files, "infra/terraform/envs/prod/main.tf").contains("222222222222"));
    assert!(file(&files, "infra/terraform/vali-bootstrap/dev/main.tf").contains("aws_s3_bucket_versioning"));
    assert!(file(&files, "infra/terraform/vali-bootstrap/prod/main.tf").contains("api-ejemplo-tfstate-222222222222"));
}

#[test]
fn nobody_reaches_the_service_until_an_address_is_given() {
    let files = render(&spec(), &options()).unwrap();
    assert!(file(&files, "infra/terraform/envs/dev/main.tf").contains("allowed_cidrs = []"));
    let open = Options { allowed_cidr: Some("203.0.113.7/32".into()), ..options() };
    let files = render(&spec(), &open).unwrap();
    assert!(file(&files, "infra/terraform/envs/dev/main.tf").contains(r#"allowed_cidrs = ["203.0.113.7/32"]"#));
}

#[test]
fn environments_of_one_account_cannot_share_names() {
    let mut value = spec();
    value["environments"][1]["identity"]["accountId"] = json!("111111111111");
    assert!(render(&value, &options()).unwrap_err().contains("api-ejemplo"));
    value["environments"][1]["registry"]["repository"] = json!("api-prod");
    let files = render(&value, &options()).unwrap();
    let bootstraps = files.iter().filter(|f| f.path.contains("vali-bootstrap")).count();
    assert_eq!(bootstraps, 1, "una cuenta, un bucket");
}

#[test]
fn nothing_from_the_spec_can_break_out_of_a_string() {
    for (pointer, bad) in [
        ("/environments/0/target/cluster", "a\"b"),
        ("/environments/0/registry/repository", "a${file(\"x\")}"),
        ("/environments/0/identity/region", "us east"),
        ("/environments/0/identity/accountId", "1"),
    ] {
        let mut value = spec();
        *value.pointer_mut(pointer).unwrap() = json!(bad);
        assert!(render(&value, &options()).is_err(), "{pointer}={bad}");
    }
    for health in ["health", "/a\"b", "/${x}"] {
        assert!(render(&spec(), &Options { health_path: health.into(), ..options() }).is_err(), "{health}");
    }
    assert!(render(&spec(), &Options { allowed_cidr: Some("0.0.0.0/0\"]".into()), ..options() }).is_err());
}

#[test]
fn needs_an_aws_environment_and_a_place_for_the_state() {
    let mut value = spec();
    value.as_object_mut().unwrap().remove("infra");
    assert!(render(&value, &options()).unwrap_err().contains("\"infra\""));

    let mut value = spec();
    value["infra"]["dir"] = json!("infra/terraform");
    assert!(render(&value, &options()).unwrap_err().contains("{environment}"));
}

#[test]
fn the_state_stays_in_the_region_of_its_bucket() {
    let mut value = spec();
    value["environments"][1]["identity"]["accountId"] = json!("111111111111");
    value["environments"][1]["identity"]["region"] = json!("eu-west-1");
    let files = render(&value, &options()).unwrap();
    let prod = file(&files, "infra/terraform/envs/prod/main.tf");
    assert!(prod.contains(r#"region       = "us-east-1""#) && prod.contains(r#"region = "eu-west-1""#), "{prod}");
}

#[test]
fn the_task_runs_on_the_architecture_of_the_image() {
    let mut value = spec();
    value["images"][0]["platform"] = json!("linux/arm64");
    let files = render(&value, &options()).unwrap();
    assert!(file(&files, "infra/terraform/envs/dev/main.tf").contains(r#"architecture  = "ARM64""#));
    value["images"][0]["platform"] = json!("windows/amd64");
    assert!(render(&value, &options()).is_err());
}

#[test]
fn names_that_aws_would_reject_stop_here() {
    let mut value = spec();
    value["environments"][0]["registry"]["repository"] = json!("Api");
    assert!(render(&value, &options()).is_err());
    let mut value = spec();
    value["name"] = json!("日本");
    assert!(render(&value, &options()).is_err());
}
