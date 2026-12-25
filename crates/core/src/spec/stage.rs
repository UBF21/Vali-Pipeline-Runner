//! Stages, pasos y catálogo de acciones.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::Event;

const DEFAULT_TIMEOUT_SECONDS: u64 = 1800;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    #[default]
    None,
    Plan,
    Deploy,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Runner {
    #[default]
    Any,
    Local,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum History {
    #[default]
    Shallow,
    Full,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Block,
    Report,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Stage {
    pub name: String,
    pub template: Option<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    pub when: Option<Vec<Event>>,
    #[serde(default)]
    pub access: Access,
    #[serde(default)]
    pub runner: Runner,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default = "default_fail_fast")]
    pub fail_fast: bool,
    #[serde(default)]
    pub tools: BTreeMap<String, String>,
    pub image: Option<String>,
    #[serde(default)]
    pub history: History,
    #[serde(default)]
    pub services: Vec<Service>,
    #[serde(default)]
    pub produces: Vec<Artifact>,
    #[serde(default)]
    pub consumes: Vec<String>,
    #[serde(default)]
    pub docker: bool,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    pub steps: Vec<Step>,
}

fn default_fail_fast() -> bool {
    true
}

fn default_timeout() -> u64 {
    DEFAULT_TIMEOUT_SECONDS
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub name: String,
    pub image: String,
    #[serde(default)]
    pub env: BTreeMap<String, EnvValue>,
    /// Comando que sale con 0 cuando el servicio está listo.
    pub ready: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Step {
    pub name: Option<String>,
    pub run: Option<String>,
    pub action: Option<Action>,
    #[serde(default)]
    pub params: ActionParams,
    #[serde(default)]
    pub env: BTreeMap<String, EnvValue>,
    pub working_directory: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionParams {
    pub image: Option<String>,
    pub command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnvValue {
    Value(String),
    Var(String),
    Secret(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Action {
    InstallDependencies,
    BuildImage,
    ScanImage,
    PublishImage,
    TerraformValidate,
    TerraformPlan,
    TerraformApply,
    RunMigrations,
    DeployApp,
    SmokeTest,
}

impl Action {
    pub fn required_access(self) -> Access {
        match self {
            Self::InstallDependencies | Self::BuildImage | Self::ScanImage | Self::TerraformValidate => Access::None,
            Self::TerraformPlan => Access::Plan,
            Self::PublishImage | Self::TerraformApply | Self::RunMigrations | Self::DeployApp | Self::SmokeTest => {
                Access::Deploy
            }
        }
    }

    pub fn needs_image(self) -> bool {
        matches!(self, Self::BuildImage | Self::ScanImage | Self::PublishImage | Self::RunMigrations | Self::DeployApp)
    }

    pub fn needs_docker(self) -> bool {
        matches!(self, Self::BuildImage | Self::ScanImage | Self::PublishImage)
    }
}
