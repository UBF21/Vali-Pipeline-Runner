//! La identidad de una VPS: la llave privada que la máquina del usuario ya tiene.

use std::collections::BTreeMap;

use vali_core::ports::{CloudAccount, ProviderError};
use vali_core::spec::{Environment, Identity};

type Env = BTreeMap<String, String>;
/// Lee una variable de entorno de la máquina.
type Lookup = Box<dyn Fn(&str) -> Option<String>>;

pub struct SshKey {
    variable: String,
    lookup: Lookup,
}

impl SshKey {
    /// `None` si el ambiente no es una VPS.
    pub fn new(environment: &Environment) -> Option<Self> {
        Self::with_lookup(environment, Box::new(|name| std::env::var(name).ok()))
    }

    fn with_lookup(environment: &Environment, lookup: Lookup) -> Option<Self> {
        let Identity::Ssh { key_path_variable, .. } = &environment.identity else { return None };
        Some(Self { variable: key_path_variable.clone(), lookup })
    }
}

impl CloudAccount for SshKey {
    /// La llave viaja por entorno al contenedor, que la escribe con sus propios permisos.
    fn credentials(&self) -> Result<Env, ProviderError> {
        let unavailable = ProviderError::Unavailable;
        let path = (self.lookup)(&self.variable)
            .ok_or_else(|| unavailable(format!("define {} con la ruta de la llave SSH", self.variable)))?;
        let key =
            std::fs::read_to_string(&path).map_err(|e| unavailable(format!("no se pudo leer la llave {path}: {e}")))?;
        if !key.contains("PRIVATE KEY") {
            return Err(unavailable(format!("{path} no es una llave privada")));
        }
        if encrypted(&key) {
            return Err(unavailable(format!("{path} tiene contraseña; usa una llave de despliegue sin ella")));
        }
        Ok(Env::from([("VALI_SSH_KEY".to_owned(), key.replace('\r', ""))]))
    }

    fn secret(&self, _: &Env, id: &str) -> Result<String, ProviderError> {
        let message = format!("el secreto '{id}' es de una nube; en una VPS usa `\"kind\": \"native\"`");
        Err(ProviderError::Unavailable(message))
    }
}

/// En el formato de OpenSSH el cifrado va dentro del cuerpo: sin contraseña empieza por `none`.
fn encrypted(key: &str) -> bool {
    const PLAIN: &str = "b3BlbnNzaC1rZXktdjEAAAAABG5vbmU";
    let openssh = key.split_once("BEGIN OPENSSH PRIVATE KEY-----");
    openssh.map_or_else(|| key.contains("ENCRYPTED"), |(_, body)| !body.trim_start().starts_with(PLAIN))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use vali_core::spec::PipelineSpec;

    use super::*;

    fn key(content: Option<&str>) -> Result<Env, ProviderError> {
        let spec = PipelineSpec::from_json(include_str!("../../../docs/ejemplos/vps-ssh.json")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("llave");
        if let Some(content) = content {
            std::fs::write(&path, content).unwrap();
        }
        let path = path.to_string_lossy().into_owned();
        let lookup = move |name: &str| (name == "VPS_SSH_KEY_PATH").then(|| path.clone());
        SshKey::with_lookup(&spec.environments[0], Box::new(lookup)).unwrap().credentials()
    }

    #[test]
    fn reads_the_key_without_windows_line_endings() {
        let env = key(Some("-----BEGIN PRIVATE KEY-----\r\nabc\r\n")).unwrap();
        assert_eq!(env["VALI_SSH_KEY"], "-----BEGIN PRIVATE KEY-----\nabc\n");
    }

    #[test]
    fn a_missing_or_wrong_file_stops_the_deploy() {
        assert!(key(None).is_err());
        assert!(key(Some("ssh-ed25519 AAAA publica")).is_err());
        assert!(key(Some("-----BEGIN ENCRYPTED PRIVATE KEY-----\n")).is_err());
        let openssh = |body: &str| key(Some(&format!("-----BEGIN OPENSSH PRIVATE KEY-----\n{body}\n")));
        assert!(openssh("b3BlbnNzaC1rZXktdjEAAAAACmFlczI1Ni1jdHI").is_err(), "con contraseña");
        assert!(openssh("b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ").is_ok());
    }
}
