//! El catálogo de acciones como scripts POSIX. Los ejecutan igual el motor local y la nube.
//!
//! Variable que da quien ejecuta: `VALI_SHORT_SHA`.

use super::{aws, azure, ssh};
use crate::spec::{Action, Environment, Identity, PipelineSpec, Step, Target};

pub(super) const AWS_CLI: (&str, &str) = ("aws-cli", "2.39.1");
const TERRAFORM: (&str, &str) = ("terraform", "1.17.3");

const INSTALL_DEPENDENCIES: &str = r#"has() { for f in "$@"; do [ -e "$f" ] && return 0; done; return 1; }
if [ -f bun.lock ] || [ -f bun.lockb ]; then bun install --frozen-lockfile
elif [ -f pnpm-lock.yaml ]; then pnpm install --frozen-lockfile
elif [ -f yarn.lock ]; then yarn install --frozen-lockfile
elif [ -f package-lock.json ]; then npm ci
elif has ./*.sln ./*.slnx ./*.csproj; then dotnet restore
else echo "No hay un lockfile ni una solución de .NET en $(pwd)" >&2; exit 1
fi"#;

/// Herramienta que la acción necesita si el spec no fija otra versión.
pub(super) fn default_tool(action: Action, to: Option<&Environment>) -> Option<(&'static str, &'static str)> {
    let aws = !to.is_some_and(|e| is_vps(e) || is_azure(e));
    match action {
        Action::ScanImage => Some(("trivy", "0.77.0")),
        Action::TerraformValidate | Action::TerraformPlan | Action::TerraformApply => Some(TERRAFORM),
        Action::PublishImage | Action::DeployApp | Action::RunMigrations if aws => Some(AWS_CLI),
        _ => None,
    }
}

/// Lo que el ambiente todavía no sabe hacer, dicho antes de empezar.
pub(super) fn supported(action: Action, environment: &Environment) -> Result<(), &'static str> {
    let Target::AzureContainerApp { migration_job, .. } = &environment.target else { return Ok(()) };
    match action {
        Action::TerraformPlan | Action::TerraformApply => {
            Err("Terraform contra Azure todavía no corre en local; aplícalo aparte")
        }
        Action::RunMigrations if migration_job.is_none() => {
            Err("para migrar en Azure indica el job en `target.migrationJob`")
        }
        _ => Ok(()),
    }
}

fn is_azure(environment: &Environment) -> bool {
    matches!(environment.target, Target::AzureContainerApp { .. })
}

/// `None` si la acción todavía no se puede ejecutar.
pub(super) fn script(spec: &PipelineSpec, step: &Step, action: Action, to: Option<&Environment>) -> Option<String> {
    if let Some(server) = to.filter(|e| is_vps(e)) {
        let name = step.params.image.as_deref().map(str::to_lowercase);
        let command = step.params.command.as_deref();
        match action {
            Action::PublishImage => return Some(ssh::publish(server, &name?, &image_reference(step)?)),
            Action::DeployApp => return Some(ssh::deploy(server, &name?)),
            Action::RunMigrations => return Some(ssh::migrate(server, &name?, &quote(command?))),
            _ => {}
        }
    }
    if to.is_some_and(is_azure) {
        let command = step.params.command.as_deref();
        match action {
            Action::PublishImage => return Some(azure::publish(&image_reference(step)?)),
            Action::DeployApp => return Some(azure::deploy()),
            Action::RunMigrations => return Some(azure::migrate(&quote(command?))),
            _ => {}
        }
    }
    match action {
        Action::InstallDependencies => Some(INSTALL_DEPENDENCIES.to_owned()),
        Action::BuildImage => build_image(spec, step),
        Action::ScanImage => Some(format!(
            "trivy image --severity CRITICAL,HIGH --ignore-unfixed --exit-code 1 --no-progress {}",
            image_reference(step)?
        )),
        Action::TerraformValidate => terraform_validate(spec),
        Action::PublishImage => Some(aws::publish(&image_reference(step)?)),
        Action::DeployApp => Some(aws::deploy()),
        Action::RunMigrations => Some(aws::migrate(&quote(step.params.command.as_deref()?))),
        Action::SmokeTest => Some(SMOKE_TEST.to_owned()),
        Action::TerraformPlan => terraform(spec, TERRAFORM_PLAN),
        Action::TerraformApply => terraform(spec, TERRAFORM_APPLY),
    }
}

fn is_vps(environment: &Environment) -> bool {
    matches!(environment.target, Target::SshCompose { .. })
}

fn terraform(spec: &PipelineSpec, then: &str) -> Option<String> {
    // La carpeta por ambiente se resuelve al ejecutar
    let dir = quote(&spec.infra.as_ref()?.dir).replace("{environment}", "'\"$VALI_ENVIRONMENT\"'");
    Some(format!("cd {dir}\nterraform init -input=false >/dev/null\n{then}"))
}

fn build_image(spec: &PipelineSpec, step: &Step) -> Option<String> {
    let image = spec.image(step.params.image.as_deref()?)?;
    let platform = image.platform.as_ref().map(|p| format!("--platform {} ", quote(p))).unwrap_or_default();
    Some(format!(
        "docker build --provenance=false {platform}-t {} -f {} {}",
        image_reference(step)?,
        quote(&image.dockerfile),
        quote(&image.context),
    ))
}

fn image_reference(step: &Step) -> Option<String> {
    let name = step.params.image.as_deref()?.to_lowercase();
    Some(format!("\"vali-local/{name}:sha-$VALI_SHORT_SHA\""))
}

const SMOKE_TEST: &str = r#": "${URL:?el paso necesita la variable URL}"
curl --fail --silent --show-error --retry 10 --retry-delay 6 --retry-all-errors --max-time 20 -o /dev/null "$URL"
echo "$URL responde""#;

const TERRAFORM_PLAN: &str = "terraform plan -input=false";

const TERRAFORM_APPLY: &str = r#"# Sin backend remoto el state moriría con este contenedor
backend=$(jq -r '.backend.type // "local"' .terraform/terraform.tfstate 2>/dev/null || echo local)
if [ "$backend" = local ]; then
  echo "$(pwd) no tiene un backend remoto; no se aplica" >&2
  exit 1
fi
plan=$(mktemp)
terraform plan -input=false -out="$plan"
# Cada orden por separado: en una tubería, un `show` fallido dejaría la lista vacía y se aplicaría a ciegas
shown=$(mktemp)
terraform show -json "$plan" >"$shown"
test -s "$shown"
destroyed=$(jq -er '[.resource_changes[]? | select(.change.actions | index("delete")) | .address] | join(" ")' "$shown")
if [ -n "$destroyed" ]; then
  echo "el plan borra o reemplaza, y eso no se aplica solo: $destroyed" >&2
  exit 1
fi
terraform apply -input=false "$plan""#;

fn terraform_validate(spec: &PipelineSpec) -> Option<String> {
    let infra = spec.infra.as_ref()?;
    let mut lines = vec![format!("terraform fmt -check -recursive {}", quote(&infra.root))];
    // Una VPS no tiene Terraform propio (PLANO.md, sección 3)
    let cloud = spec.environments.iter().filter(|e| !matches!(e.identity, Identity::Ssh { .. }));
    for environment in cloud {
        let dir = quote(&infra.dir.replace("{environment}", &environment.name));
        lines.push(format!("echo \"-- {}\"", environment.name));
        lines
            .push(format!("(cd {dir} && terraform init -backend=false -input=false >/dev/null && terraform validate)"));
    }
    Some(lines.join("\n"))
}

/// Comillas simples de POSIX: nada de lo que hay dentro se interpreta.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}
