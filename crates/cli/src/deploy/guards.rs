//! Las guardas de PLANO.md, sección 6.

use std::fs::{File, TryLockError};
use std::io::{IsTerminal, Write};

use vali_core::ports::RepoProvider;
use vali_core::spec::{Environment, Identity, PipelineSpec};
use vali_dialect_github::GhCli;

use crate::run::{git, spec_is_committed};
use crate::{Exit, Location};

fn refuse(message: &str) -> Exit {
    eprintln!("{message}");
    Exit::Refused
}

/// Dice sobre qué cuenta, clúster y servicio se escribe.
pub fn committed_spec(location: &Location) -> Result<(), Exit> {
    if spec_is_committed(location) {
        return Ok(());
    }
    Err(refuse("El spec tiene cambios sin commit; no se toca ningún ambiente con él."))
}

/// Solo se despliega lo que ya está en la rama del ambiente en el remoto.
pub fn deployable_commit(location: &Location, environment: &Environment) -> Result<String, Exit> {
    let branch = &environment.branch;
    let fetched = git(&location.repo, &["fetch", "-q", "--end-of-options", "origin", branch]);
    let remote = fetched.and_then(|_| git(&location.repo, &["rev-parse", "FETCH_HEAD"]));
    let remote = remote.ok_or_else(|| {
        eprintln!("No se pudo traer origin/{branch}.");
        Exit::NotReady
    })?;
    match git(&location.repo, &["rev-parse", "HEAD"]) {
        Some(head) if head == remote => Ok(head),
        head => {
            let head = head.unwrap_or_default();
            Err(refuse(&format!("HEAD ({head:.7}) no es origin/{branch} ({remote:.7}): se despliega lo ya mergeado.")))
        }
    }
}

/// Con el CI en GitHub, desplegar desde aquí pisaría lo que hace el workflow.
pub fn local_mode(location: &Location, spec: &PipelineSpec) -> Result<(), Exit> {
    let name = spec.policy.provider_variable.as_deref().unwrap_or("CI_PROVIDER");
    let provider = GhCli { repo: location.repo.clone() };
    match provider.variable(name) {
        Ok(Some(value)) if value == "local" => Ok(()),
        Ok(_) => Err(refuse(&format!("La variable {name} del repo no es `local`. Cámbiala o usa --force-local."))),
        Err(e) => Err(refuse(&format!("No se pudo leer {name} ({e}). Si despliegas igual, usa --force-local."))),
    }
}

/// Un ambiente protegido pide escribir su nombre.
pub fn confirm(environment: &Environment, given: Option<&str>) -> Result<(), Exit> {
    if !environment.protected {
        return Ok(());
    }
    let name = &environment.name;
    let answer = match given {
        Some(given) => given.to_owned(),
        None if std::io::stdin().is_terminal() => ask(name),
        None => return Err(refuse(&format!("'{name}' está protegido: añade --confirm={name}"))),
    };
    if answer == *name { Ok(()) } else { Err(refuse("No coincide; no se hace nada.")) }
}

fn ask(name: &str) -> String {
    print!("'{name}' está protegido. Escribe su nombre para continuar: ");
    let mut answer = String::new();
    // Sin poder preguntar o leer, la respuesta vacía no confirma nada
    if std::io::stdout().flush().is_err() || std::io::stdin().read_line(&mut answer).is_err() {
        return String::new();
    }
    answer.trim().to_owned()
}

/// Un despliegue a la vez por ambiente en esta máquina; se suelta al soltar el archivo.
pub fn lock(environment: &Environment) -> Result<File, Exit> {
    let account = match &environment.identity {
        Identity::Aws { account_id, .. } => account_id.as_str(),
        Identity::Ssh { host, .. } => host.as_str(),
        Identity::Azure { subscription_id, .. } => subscription_id.as_str(),
    };
    let target = format!("{account}-{}", environment.name).replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    let path = std::env::temp_dir().join(format!("vali-deploy-{target}.lock"));
    let file = File::options().create(true).truncate(false).write(true).open(&path).map_err(|e| {
        eprintln!("no se pudo crear el candado {}: {e}", path.display());
        Exit::NotReady
    })?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => {
            Err(refuse(&format!("Ya hay un despliegue en curso en '{}'.", environment.name)))
        }
        Err(TryLockError::Error(e)) => {
            eprintln!("no se pudo tomar el candado {}: {e}", path.display());
            Err(Exit::NotReady)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(index: usize) -> Environment {
        let spec = PipelineSpec::from_json(include_str!("../../../../docs/ejemplos/aws-ecs.json")).unwrap();
        spec.environments[index].clone()
    }

    #[test]
    fn a_protected_environment_needs_its_exact_name() {
        assert!(confirm(&environment(0), None).is_ok(), "dev no está protegido");
        assert!(confirm(&environment(1), Some("prod")).is_ok());
        assert!(matches!(confirm(&environment(1), Some("dev")), Err(Exit::Refused)));
    }

    #[test]
    fn only_one_deploy_at_a_time() {
        let mut target = environment(0);
        target.name = format!("prueba-{}", std::process::id());
        let first = lock(&target).unwrap();
        assert!(matches!(lock(&target), Err(Exit::Refused)));
        // Explícito: un proceso lanzado por otra prueba puede heredar el archivo un instante y retener el candado
        first.unlock().unwrap();
        assert!(lock(&target).is_ok());
    }
}
