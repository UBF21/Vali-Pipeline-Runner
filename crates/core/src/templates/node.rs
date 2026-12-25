//! Node: solo los scripts que el proyecto ya define.

use serde_json::{Map, Value, json};

use super::{Proposal, step};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PackageManager {
    #[default]
    Npm,
    Pnpm,
    Yarn,
    Bun,
}

#[derive(Debug, Clone, Default)]
pub struct NodeFacts {
    pub manager: PackageManager,
    pub manager_version: Option<String>,
    pub node_version: String,
    pub scripts: Vec<String>,
    /// Hay al menos un archivo de test.
    pub has_tests: bool,
    pub has_tsconfig: bool,
    /// Un `tsconfig.json` que solo apunta a otros: `tsc --noEmit` no comprobaría nada.
    pub tsconfig_references: bool,
    pub has_lockfile: bool,
    /// Hay dependencias en un lockfile que OSV-Scanner sabe leer.
    pub auditable: bool,
}

impl PackageManager {
    fn command(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
        }
    }

    /// npm viene con Node.
    fn tool(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Npm => None,
            Self::Pnpm => Some(("pnpm", "10")),
            Self::Yarn => Some(("yarn", "1")),
            // Los `bun.lock` actuales no los leen versiones anteriores a 1.4
            Self::Bun => Some(("bun", "1.4")),
        }
    }
}

impl NodeFacts {
    pub(super) fn tools(&self, tools: &mut Map<String, Value>) {
        tools.insert("node".into(), json!(self.node_version));
        if let Some((tool, default)) = self.manager.tool() {
            tools.insert(tool.into(), json!(self.manager_version.as_deref().unwrap_or(default)));
        }
    }

    fn has(&self, script: &str) -> bool {
        self.scripts.iter().any(|s| s == script)
    }

    fn run(&self, script: &str) -> String {
        match (self.manager, script) {
            // `bun test` es el runner de Bun, no el script del proyecto
            (PackageManager::Npm, "test") => "npm test".into(),
            (manager, script) => format!("{} run {script}", manager.command()),
        }
    }
}

pub(super) fn quality(node: &NodeFacts, proposal: &mut Proposal) {
    if !node.has_lockfile {
        return proposal.omit("Calidad de Node", "no hay lockfile; sin él la instalación no es reproducible");
    }
    let mut steps = vec![json!({ "action": "InstallDependencies" })];
    for (script, name) in [("format:check", "Formato"), ("lint", "Lint"), ("typecheck", "Tipos")] {
        if node.has(script) {
            steps.push(step(name, node.run(script)));
        } else if script == "typecheck" && node.has_tsconfig && !node.tsconfig_references {
            steps.push(step(name, "npx --no-install tsc --noEmit"));
        } else {
            let why = if script == "typecheck" && node.tsconfig_references {
                " y `tsconfig.json` usa `references`"
            } else {
                ""
            };
            proposal.omit(name, &format!("no hay script `{script}`{why}"));
        }
    }
    tests(node, &mut steps, proposal);
    if node.has("build") {
        steps.push(step("Build", node.run("build")));
    } else {
        proposal.omit("Build", "no hay script `build`");
    }
    if steps.len() == 1 {
        return proposal.omit("Calidad de Node", "no hay ningún script que comprobar");
    }
    proposal.add("calidad-node", json!({ "name": "calidad", "steps": steps }));
}

fn tests(node: &NodeFacts, steps: &mut Vec<Value>, proposal: &mut Proposal) {
    if node.has("test") && node.has_tests {
        steps.push(step("Tests", node.run("test")));
    } else {
        proposal.omit("Tests", "no encontré un script `test` con archivos de test");
    }
    // No se adivina qué base de datos o variables necesitan
    if let Some(script) = node.scripts.iter().find(|s| matches!(s.as_str(), "test:int" | "test:integration")) {
        proposal.omit("Integración", &format!("hay `{script}`; añade un stage con sus `services`"));
    }
}
