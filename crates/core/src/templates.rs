//! Comprobaciones recomendadas (PLANTILLAS.md). Sin evidencia en el repo, no se añade nada.

mod common;
mod dotnet;
mod node;

use serde_json::{Map, Value, json};

pub use dotnet::DotnetFacts;
pub use node::{NodeFacts, PackageManager};

/// Lo que se vio en el repo. La detección (leer archivos) es cosa de quien presenta.
#[derive(Debug, Clone, Default)]
pub struct RepoFacts {
    pub name: String,
    /// Rama que recibe los PR.
    pub branch: String,
    pub node: Option<NodeFacts>,
    pub dotnet: Option<DotnetFacts>,
    pub dockerfile: bool,
    pub shell_scripts: bool,
    pub workflows: bool,
    /// Carpetas con `*.tf`.
    pub terraform_dirs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Template {
    pub name: &'static str,
    pub description: &'static str,
    pub stage: Value,
}

#[derive(Debug, Clone, Default)]
pub struct Proposal {
    pub templates: Vec<Template>,
    /// Lo que no se añadió y por qué.
    pub omitted: Vec<String>,
}

const VERSION: u32 = 1;

/// Nombres y descripciones de todas las plantillas, se apliquen o no.
pub const CATALOG: [(&str, &str); 7] = [
    ("secretos", "Secretos en el código y su historial"),
    ("revision-estatica", "Dependencias, Dockerfile, shell, workflows e infraestructura"),
    ("sast", "Análisis estático de seguridad"),
    ("calidad-node", "Formato, lint, tipos, tests y build de Node"),
    ("calidad-dotnet", "Formato, build y tests de .NET"),
    ("imagen", "Construir y escanear la imagen"),
    ("terraform", "Formato y validez de Terraform"),
];

pub fn propose(facts: &RepoFacts) -> Proposal {
    let mut proposal = Proposal::default();
    common::secrets(&mut proposal);
    common::review(facts, &mut proposal);
    common::sast(facts, &mut proposal);
    if let Some(node) = &facts.node {
        node::quality(node, &mut proposal);
    }
    if let Some(dotnet) = &facts.dotnet {
        dotnet::quality(dotnet, &mut proposal);
    }
    common::image(facts, &mut proposal);
    common::terraform(facts, &mut proposal);
    proposal
}

/// Un spec nuevo con las plantillas elegidas.
pub fn spec_json(facts: &RepoFacts, templates: &[Template]) -> Value {
    let mut tools = Map::new();
    if let Some(node) = &facts.node {
        node.tools(&mut tools);
    }
    if let Some(dotnet) = &facts.dotnet {
        tools.insert("dotnet".into(), json!(dotnet.version));
    }
    let branches = [&facts.branch];
    let mut spec = json!({
        "schemaVersion": crate::spec::SCHEMA_VERSION,
        "name": facts.name,
        "tools": tools,
        "triggers": [
            { "event": "pullRequest", "branches": branches },
            { "event": "push", "branches": branches }
        ],
        "stages": templates.iter().map(|t| &t.stage).collect::<Vec<_>>()
    });
    if facts.dockerfile {
        spec["images"] = json!([{ "name": common::IMAGE_NAME }]);
    }
    spec
}

impl Proposal {
    fn add(&mut self, name: &'static str, mut stage: Value) {
        let description = CATALOG.iter().find(|(known, _)| *known == name).map_or("", |(_, text)| *text);
        stage["template"] = json!(format!("{name}@{VERSION}"));
        self.templates.push(Template { name, description, stage });
    }

    fn omit(&mut self, what: &str, why: &str) {
        self.omitted.push(format!("{what}: {why}"));
    }
}

fn step(name: &str, command: impl Into<String>) -> Value {
    json!({ "name": name, "run": command.into() })
}
