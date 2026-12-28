//! La identidad y los secretos de Azure a través de la CLI de la máquina, que ya tiene la sesión del usuario.

use std::collections::BTreeMap;
use std::process::{Command, Stdio};

use vali_core::ports::{CloudAccount, ProviderError};
use vali_core::spec::{Environment, Identity, Registry};

type Env = BTreeMap<String, String>;
/// Ejecuta `az` con esos argumentos; el error es lo que escribió.
type Runner = Box<dyn Fn(&[&str]) -> Result<String, String>>;

pub struct AzureCli {
    tenant: String,
    subscription: String,
    registry: String,
    run: Runner,
}

impl AzureCli {
    /// `None` si el ambiente no es de Azure.
    pub fn new(environment: &Environment) -> Option<Self> {
        Self::with_runner(environment, Box::new(az))
    }

    fn with_runner(environment: &Environment, run: Runner) -> Option<Self> {
        let (Identity::Azure { tenant_id, subscription_id, .. }, Registry::Acr { name, .. }) =
            (&environment.identity, &environment.registry)
        else {
            return None;
        };
        Some(Self { tenant: tenant_id.clone(), subscription: subscription_id.clone(), registry: name.clone(), run })
    }

    /// Siempre con la suscripción del ambiente, no con la que la sesión tenga elegida.
    fn call(&self, args: &[&str]) -> Result<String, ProviderError> {
        let args = [args, &["--subscription", &self.subscription, "--output", "tsv"]].concat();
        (self.run)(&args).map_err(ProviderError::Unavailable)
    }

    fn value(&self, args: &[&str]) -> Result<String, ProviderError> {
        let value = self.call(args)?;
        if value.is_empty() {
            return Err(ProviderError::Unavailable(format!("`az {}` no devolvió nada", args.join(" "))));
        }
        Ok(value)
    }
}

impl CloudAccount for AzureCli {
    /// Dos tokens temporales, solo si la sesión es del inquilino que dice el spec.
    fn credentials(&self) -> Result<Env, ProviderError> {
        let tenant = self.value(&["account", "show", "--query", "tenantId"])?;
        if !tenant.eq_ignore_ascii_case(&self.tenant) {
            return Err(ProviderError::Refused(format!(
                "la sesión de `az` es del inquilino {tenant} y el ambiente es del {}",
                self.tenant
            )));
        }
        let arm = self.value(&["account", "get-access-token", "--query", "accessToken"])?;
        let acr = ["acr", "login", "--name", &self.registry, "--expose-token", "--query", "accessToken"];
        Ok(Env::from([("VALI_AZURE_TOKEN".into(), arm), ("VALI_ACR_TOKEN".into(), self.value(&acr)?)]))
    }

    /// `id` es `<almacén>/<secreto>`.
    fn secret(&self, _: &Env, id: &str) -> Result<String, ProviderError> {
        let (vault, name) = id
            .split_once('/')
            .ok_or_else(|| ProviderError::Unavailable(format!("'{id}' no es un secreto de Key Vault")))?;
        self.value(&["keyvault", "secret", "show", "--vault-name", vault, "--name", name, "--query", "value"])
    }
}

fn az(args: &[&str]) -> Result<String, String> {
    // En Windows la CLI es un .cmd y `Command` no lo encuentra sin la extensión
    let program = if cfg!(windows) { "az.cmd" } else { "az" };
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("no se pudo ejecutar `az` (instala la Azure CLI y ejecuta `az login`): {e}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
    }
    Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use vali_core::spec::PipelineSpec;

    use super::*;

    const TENANT: &str = "00000000-0000-0000-0000-000000000001";

    fn client(tenant: &'static str) -> AzureCli {
        let spec = PipelineSpec::from_json(include_str!("../../../docs/ejemplos/azure-container-app.json")).unwrap();
        let run = move |args: &[&str]| {
            assert!(args.contains(&"--subscription"), "{args:?}");
            match args[..2] {
                ["account", "show"] => Ok(tenant.to_owned()),
                ["account", "get-access-token"] => Ok("token-arm".to_owned()),
                ["acr", "login"] => Ok("token-acr".to_owned()),
                ["keyvault", "secret"] if args.contains(&"smoke") => Ok("valor".to_owned()),
                _ => Err("sin permiso".to_owned()),
            }
        };
        AzureCli::with_runner(&spec.environments[0], Box::new(run)).unwrap()
    }

    #[test]
    fn hands_over_two_tokens_for_the_tenant_of_the_spec() {
        let env = client(TENANT).credentials().unwrap();
        assert_eq!((env["VALI_AZURE_TOKEN"].as_str(), env["VALI_ACR_TOKEN"].as_str()), ("token-arm", "token-acr"));
        let error = client("otro").credentials().unwrap_err();
        assert!(matches!(error, ProviderError::Refused(_)), "{error}");
    }

    #[test]
    fn reads_a_secret_from_its_vault() {
        assert_eq!(client(TENANT).secret(&Env::new(), "kv-api-ejemplo/smoke").unwrap(), "valor");
        assert!(client(TENANT).secret(&Env::new(), "kv-api-ejemplo/otro").is_err());
        assert!(client(TENANT).secret(&Env::new(), "sin-almacen").is_err());
    }
}
