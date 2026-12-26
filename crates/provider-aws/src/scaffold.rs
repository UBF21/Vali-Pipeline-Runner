//! Terraform inicial para los ambientes `aws-ecs` de un repo que no tiene ninguno (ADR 0008).

use vali_core::ports::RenderedFile;
use vali_core::spec::{Environment, Identity, PipelineSpec, Registry, StateKind, Target};

const MODULE: &str = include_str!("scaffold/module.tf");
const ENVIRONMENT: &str = include_str!("scaffold/environment.tf");
const BOOTSTRAP: &str = include_str!("scaffold/bootstrap.tf");

const PLACEHOLDER: &str = "{environment}";
const EXAMPLE: &str = r#""infra": { "source": "existing", "root": "infra/terraform",
  "dir": "infra/terraform/envs/{environment}", "state": { "kind": "s3", "lock": "lockfile" } }"#;

pub struct Options {
    /// El puerto en el que escucha la aplicación.
    pub port: u16,
    pub health_path: String,
    /// Quién puede llegar al balanceador; sin definir, nadie.
    pub allowed_cidr: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ScaffoldError {
    #[error("falta decir dónde va el Terraform; añade al spec:\n  {EXAMPLE}")]
    NoInfra,
    #[error("no hay ningún ambiente `aws` con destino `aws-ecs` y registro `ecr`")]
    NoEnvironment,
    #[error("{0}")]
    Invalid(String),
}

struct Aws<'a> {
    environment: &'a str,
    account: &'a str,
    region: &'a str,
    repository: &'a str,
    cluster: &'a str,
    service: &'a str,
}

pub fn scaffold(spec: &PipelineSpec, options: &Options) -> Result<Vec<RenderedFile>, ScaffoldError> {
    let infra = spec.infra.as_ref().ok_or(ScaffoldError::NoInfra)?;
    if infra.state.kind != StateKind::S3 {
        return Err(invalid("infra.state.kind tiene que ser `s3`"));
    }
    let environments: Vec<Aws> = spec.environments.iter().filter_map(aws).collect();
    if environments.is_empty() {
        return Err(ScaffoldError::NoEnvironment);
    }
    check(options, &environments)?;
    let architecture = architecture(spec)?;
    let (root, dir) = (infra.root.trim_end_matches('/'), infra.dir.trim_end_matches('/'));
    if environments.len() > 1 && !dir.contains(PLACEHOLDER) {
        return Err(invalid("con varios ambientes, infra.dir necesita {environment}"));
    }
    if !dir.starts_with(&format!("{root}/")) {
        return Err(invalid("infra.dir tiene que estar dentro de infra.root"));
    }

    let project = slug(&spec.name);
    if project.is_empty() {
        return Err(invalid("el nombre del spec necesita alguna letra sin tilde o un número"));
    }
    let module = format!("{root}/modules/vali-service");
    let mut files = vec![RenderedFile { path: format!("{module}/main.tf"), content: MODULE.to_owned() }];
    // Cuenta y región donde vive su bucket
    let mut accounts: Vec<(&str, &str)> = Vec::new();
    for env in &environments {
        let bucket = format!("{}-tfstate-{}", slug(&project.chars().take(40).collect::<String>()), env.account);
        let folder = dir.replace(PLACEHOLDER, env.environment);
        let known = accounts.iter().find(|(account, _)| *account == env.account);
        let state_region = known.map_or(env.region, |(_, region)| region);
        let values = [
            ("@BUCKET@", bucket),
            ("@KEY@", format!("{project}/{}/terraform.tfstate", env.environment)),
            ("@REGION@", env.region.to_owned()),
            ("@STATE_REGION@", state_region.to_owned()),
            ("@ARCHITECTURE@", architecture.to_owned()),
            ("@ACCOUNT@", env.account.to_owned()),
            ("@PROJECT@", project.clone()),
            ("@ENVIRONMENT@", env.environment.to_owned()),
            ("@MODULE@", relative(&folder, &module)),
            ("@NAME@", slug(&format!("{}-{}", env.service, env.environment))),
            ("@CLUSTER@", env.cluster.to_owned()),
            ("@SERVICE@", env.service.to_owned()),
            ("@REPOSITORY@", env.repository.to_owned()),
            ("@PORT@", options.port.to_string()),
            ("@HEALTH@", options.health_path.clone()),
            ("@CIDRS@", options.allowed_cidr.as_ref().map_or_else(|| "[]".into(), |c| format!("[\"{c}\"]"))),
        ];
        files.push(RenderedFile { path: format!("{folder}/main.tf"), content: fill(ENVIRONMENT, &values) });
        if known.is_none() {
            accounts.push((env.account, env.region));
            let path = format!("{root}/vali-bootstrap/{}/main.tf", env.environment);
            files.push(RenderedFile { path, content: fill(BOOTSTRAP, &values) });
        }
    }
    Ok(files)
}

fn aws(environment: &Environment) -> Option<Aws<'_>> {
    let (Identity::Aws { account_id, region, .. }, Registry::Ecr { repository }, Target::AwsEcs { cluster, service }) =
        (&environment.identity, &environment.registry, &environment.target)
    else {
        return None;
    };
    Some(Aws { environment: &environment.name, account: account_id, region, repository, cluster, service })
}

/// La tarea tiene que correr en la arquitectura con la que se construye la imagen.
fn architecture(spec: &PipelineSpec) -> Result<&'static str, ScaffoldError> {
    let mut found = spec.images.iter().map(|image| match image.platform.as_deref() {
        None | Some("linux/amd64") => Ok("X86_64"),
        Some("linux/arm64") => Ok("ARM64"),
        Some(other) => Err(invalid(&format!("Fargate no corre la plataforma '{other}'"))),
    });
    let first = found.next().unwrap_or(Ok("X86_64"))?;
    for next in found {
        if next? != first {
            return Err(invalid("las imágenes piden arquitecturas distintas"));
        }
    }
    Ok(first)
}

/// Cada valor acaba dentro de una cadena de HCL, donde `"` y `${` cambiarían el sentido.
fn check(options: &Options, environments: &[Aws]) -> Result<(), ScaffoldError> {
    let only = |text: &str, extra: &str| {
        !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    for env in environments {
        let account = env.account.len() == 12 && env.account.chars().all(|c| c.is_ascii_digit());
        let names = [env.environment, env.cluster, env.service].iter().all(|n| only(n, "_-"));
        if !account
            || !only(env.region, "-")
            || !only(env.repository, "._-/")
            || env.repository.chars().any(|c| c.is_ascii_uppercase())
            || !names
        {
            let message = format!("'{}': cuenta, región o nombres no válidos para Terraform", env.environment);
            return Err(invalid(&message));
        }
    }
    let health = &options.health_path;
    if !health.starts_with('/') || !only(health, "/._-") {
        let hint = "en Git Bash antepón MSYS_NO_PATHCONV=1";
        return Err(invalid(&format!("--health-path es una ruta como /health; llegó '{health}' ({hint})")));
    }
    if options.allowed_cidr.as_ref().is_some_and(|cidr| !only(cidr, "./")) {
        return Err(invalid("--allow-cidr es una dirección IPv4 como 203.0.113.7/32"));
    }
    shared_names(environments)
}

/// En una misma cuenta, dos ambientes crearían dos veces lo mismo.
fn shared_names(environments: &[Aws]) -> Result<(), ScaffoldError> {
    for (index, one) in environments.iter().enumerate() {
        let twin = environments.iter().skip(index + 1).find(|other| {
            let same_place = one.account == other.account && one.region == other.region;
            same_place && (one.repository == other.repository || one.cluster == other.cluster)
        });
        if let Some(other) = twin {
            let message = format!(
                "'{}' y '{}' están en la misma cuenta y comparten repositorio ('{}') o cluster ('{}')",
                one.environment, other.environment, one.repository, one.cluster
            );
            return Err(invalid(&message));
        }
    }
    Ok(())
}

fn invalid(message: &str) -> ScaffoldError {
    ScaffoldError::Invalid(message.to_owned())
}

/// Minúsculas, números y guiones: sirve para un bucket, un rol y un balanceador.
fn slug(text: &str) -> String {
    let dashed: String =
        text.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    dashed.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-")
}

/// La ruta de `to` vista desde la carpeta `from`; las dos son relativas al repo.
fn relative(from: &str, to: &str) -> String {
    let (from, to): (Vec<&str>, Vec<&str>) = (from.split('/').collect(), to.split('/').collect());
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = "../".repeat(from.len() - common);
    let down = to.get(common..).unwrap_or_default().join("/");
    if up.is_empty() { format!("./{down}") } else { format!("{up}{down}") }
}

fn fill(template: &str, values: &[(&str, String)]) -> String {
    values.iter().fold(template.to_owned(), |text, (key, value)| text.replace(key, value))
}
