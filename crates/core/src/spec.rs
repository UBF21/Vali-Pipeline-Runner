//! El spec tal como se escribe en `.vali-pipeline/spec.json` (PLANO.md, sección 3).

mod platform;
mod stage;

use std::collections::BTreeMap;

use serde::Deserialize;

pub use platform::{Environment, Identity, Infra, InfraSource, InfraState, Registry, StateKind, Target};
pub use stage::{Access, Action, ActionParams, Artifact, EnvValue, History, Mode, Runner, Service, Stage, Step};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum SpecError {
    #[error("el spec no es válido: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("schemaVersion {0} no está soportada (esta versión usa {SCHEMA_VERSION})")]
    UnsupportedVersion(u32),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineSpec {
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub policy: Policy,
    #[serde(default)]
    pub tools: BTreeMap<String, String>,
    pub triggers: Vec<Trigger>,
    #[serde(default)]
    pub images: Vec<Image>,
    #[serde(default)]
    pub secrets: Vec<Secret>,
    #[serde(default)]
    pub environments: Vec<Environment>,
    pub infra: Option<Infra>,
    pub stages: Vec<Stage>,
}

impl PipelineSpec {
    pub fn from_json(text: &str) -> Result<Self, SpecError> {
        let spec: Self = serde_json::from_str(text)?;
        if spec.schema_version != SCHEMA_VERSION {
            return Err(SpecError::UnsupportedVersion(spec.schema_version));
        }
        Ok(spec)
    }

    /// Eventos en los que corre un stage: los suyos o, si no declara, todos los del spec.
    pub fn events_of(&self, stage: &Stage) -> Vec<Event> {
        match &stage.when {
            Some(events) => events.clone(),
            None => self.triggers.iter().map(|t| t.event).collect(),
        }
    }

    pub fn stage(&self, name: &str) -> Option<&Stage> {
        self.stages.iter().find(|s| s.name == name)
    }

    pub fn image(&self, name: &str) -> Option<&Image> {
        self.images.iter().find(|i| i.name == name)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    pub provider_variable: Option<String>,
    pub status_context: Option<String>,
    #[serde(default)]
    pub allow_forks: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Event {
    PullRequest,
    Push,
    Manual,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub event: Event,
    #[serde(default)]
    pub branches: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    pub name: String,
    #[serde(default = "default_context")]
    pub context: String,
    #[serde(default = "default_dockerfile")]
    pub dockerfile: String,
    pub platform: Option<String>,
}

fn default_context() -> String {
    ".".into()
}

fn default_dockerfile() -> String {
    "Dockerfile".into()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Secret {
    pub name: String,
    pub source: SecretSource,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum SecretSource {
    Native,
    AwsSecretsManager { id: String },
    AzureKeyVault { vault: String, id: String },
}
