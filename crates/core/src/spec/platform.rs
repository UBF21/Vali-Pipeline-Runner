//! Environment: identidad, registro y destino intercambiables por plataforma.

use std::collections::BTreeMap;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Environment {
    pub name: String,
    pub branch: String,
    #[serde(default)]
    pub protected: bool,
    pub deploy_enabled: bool,
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    pub identity: Identity,
    pub registry: Registry,
    pub target: Target,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Identity {
    Aws {
        account_id: String,
        region: String,
        plan_role: String,
        deploy_role: String,
        local_profile: String,
    },
    Azure {
        tenant_id: String,
        subscription_id: String,
        plan_client_id: String,
        deploy_client_id: String,
    },
    Ssh {
        host: String,
        #[serde(default = "default_ssh_port")]
        port: u16,
        user: String,
        key_path_variable: String,
        host_key_fingerprint: String,
        #[serde(default)]
        requires_vpn: bool,
    },
}

fn default_ssh_port() -> u16 {
    22
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Registry {
    Ecr {
        repository: String,
    },
    Acr {
        name: String,
        repository: String,
    },
    SshTransfer {
        keep_versions: u32,
    },
    Private {
        url: String,
        repository: String,
        username: Option<String>,
        /// Nombre del secreto declarado con la contraseña del registro.
        password_secret: Option<String>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Target {
    AwsEcs {
        cluster: String,
        service: String,
    },
    SshCompose {
        remote_path: String,
        compose_file: String,
        service: String,
    },
    AzureContainerApp {
        resource_group: String,
        app: String,
        /// Job de Container Apps que ejecuta las migraciones.
        migration_job: Option<String>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Infra {
    pub source: InfraSource,
    /// Carpeta que cubre `terraform fmt`, módulos incluidos.
    pub root: String,
    /// Carpeta por ambiente; `{environment}` se sustituye por su nombre.
    pub dir: String,
    pub state: InfraState,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InfraSource {
    Existing,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InfraState {
    pub kind: StateKind,
    pub lock: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StateKind {
    Local,
    S3,
    Azurerm,
}
