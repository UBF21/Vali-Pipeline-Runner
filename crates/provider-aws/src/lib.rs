//! La identidad y los secretos de AWS a través de la CLI de la máquina, que ya tiene las sesiones del usuario.

pub mod scaffold;

use std::collections::BTreeMap;
use std::process::{Command, Stdio};

use serde_json::Value;
use vali_core::ports::{CloudAccount, ProviderError};
use vali_core::spec::{Environment, Identity};

type Env = BTreeMap<String, String>;
/// Ejecuta `aws` con esos argumentos y variables; el error es lo que escribió.
type Runner = Box<dyn Fn(&[&str], &Env) -> Result<String, String>>;

pub struct AwsCli {
    profile: String,
    account: String,
    region: String,
    run: Runner,
}

impl AwsCli {
    /// `None` si el ambiente no es de AWS.
    pub fn new(environment: &Environment) -> Option<Self> {
        Self::with_runner(environment, Box::new(aws))
    }

    fn with_runner(environment: &Environment, run: Runner) -> Option<Self> {
        let Identity::Aws { account_id, region, local_profile, .. } = &environment.identity else { return None };
        Some(Self { profile: local_profile.clone(), account: account_id.clone(), region: region.clone(), run })
    }

    fn call(&self, args: &[&str], env: &Env) -> Result<String, ProviderError> {
        (self.run)(args, env).map_err(ProviderError::Unavailable)
    }
}

impl CloudAccount for AwsCli {
    /// Credenciales temporales del perfil, solo si son de la cuenta que dice el spec.
    fn credentials(&self) -> Result<Env, ProviderError> {
        let export = ["configure", "export-credentials", "--profile", &self.profile, "--format", "process"];
        let credentials = parse_credentials(&self.call(&export, &Env::new())?)?;
        let whoami = ["sts", "get-caller-identity", "--query", "Account", "--output", "text", "--region", &self.region];
        let account = self.call(&whoami, &credentials)?;
        if account != self.account {
            return Err(ProviderError::Refused(format!(
                "el perfil '{}' es de la cuenta {account} y el ambiente es de la {}",
                self.profile, self.account
            )));
        }
        Ok(credentials)
    }

    fn secret(&self, credentials: &Env, id: &str) -> Result<String, ProviderError> {
        let args = ["secretsmanager", "get-secret-value", "--secret-id", id, "--region", &self.region];
        let args = [&args[..], &["--query", "SecretString", "--output", "text"]].concat();
        self.call(&args, credentials)
    }
}

fn parse_credentials(json: &str) -> Result<Env, ProviderError> {
    let unreadable = || ProviderError::Unavailable("`aws configure export-credentials` no dio credenciales".into());
    let value: Value = serde_json::from_str(json).map_err(|_| unreadable())?;
    let field = |name: &str| value[name].as_str().map(str::to_owned);
    let mut env = Env::new();
    env.insert("AWS_ACCESS_KEY_ID".into(), field("AccessKeyId").ok_or_else(unreadable)?);
    env.insert("AWS_SECRET_ACCESS_KEY".into(), field("SecretAccessKey").ok_or_else(unreadable)?);
    // Las llaves de larga duración no llevan token
    env.extend(field("SessionToken").map(|token| ("AWS_SESSION_TOKEN".into(), token)));
    Ok(env)
}

fn aws(args: &[&str], env: &Env) -> Result<String, String> {
    let output = Command::new("aws")
        .args(args)
        .envs(env)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("no se pudo ejecutar `aws` (instala la AWS CLI v2): {e}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
    }
    Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use vali_core::spec::PipelineSpec;

    use super::*;

    const KEYS: &str = r#"{"Version":1,"AccessKeyId":"AKIA","SecretAccessKey":"secreta","SessionToken":"token"}"#;

    fn client(account: &'static str) -> AwsCli {
        let spec = PipelineSpec::from_json(include_str!("../../../docs/ejemplos/aws-ecs.json")).unwrap();
        let run = move |args: &[&str], env: &Env| match args[0] {
            "configure" => Ok(KEYS.to_owned()),
            "sts" => {
                assert_eq!(env["AWS_SESSION_TOKEN"], "token", "se comprueba con las credenciales entregadas");
                Ok(account.to_owned())
            }
            _ => Err("sin permiso".into()),
        };
        AwsCli::with_runner(&spec.environments[0], Box::new(run)).unwrap()
    }

    #[test]
    fn the_profile_must_belong_to_the_account_of_the_environment() {
        assert_eq!(client("111111111111").credentials().unwrap()["AWS_ACCESS_KEY_ID"], "AKIA");
        let error = client("999999999999").credentials().unwrap_err();
        assert!(matches!(error, ProviderError::Refused(_)), "{error}");
    }

    #[test]
    fn incomplete_credentials_and_failed_calls_are_errors() {
        assert!(parse_credentials(r#"{"AccessKeyId":"a"}"#).is_err());
        assert!(client("111111111111").secret(&Env::new(), "x").is_err());
    }
}
