//! Las que no dependen del lenguaje.

use serde_json::{Map, Value, json};

use super::{Proposal, RepoFacts, step};

pub const IMAGE_NAME: &str = "app";
const SEMGREP: &str = "semgrep/semgrep:1.182.1";

/// Aparte del resto de la revisión: un secreto expuesto nunca pasa a «solo informar».
pub fn secrets(proposal: &mut Proposal) {
    proposal.add(
        "secretos",
        json!({ "name": "secretos", "history": "full", "tools": { "gitleaks": "8.30.1" },
            "steps": [step("Secretos", "gitleaks git --redact --no-banner .")] }),
    );
}

pub fn review(facts: &RepoFacts, proposal: &mut Proposal) {
    let mut tools = Map::new();
    let mut steps: Vec<Value> = Vec::new();
    let mut add = |tool: &str, version: &str, name: &str, command: &str| {
        tools.insert(tool.into(), json!(version));
        steps.push(step(name, command));
    };
    if facts.node.as_ref().is_some_and(|n| n.has_lockfile) {
        add("osv-scanner", "2.8.1", "Dependencias vulnerables", "osv-scanner scan source -r .");
    }
    if facts.dockerfile {
        add("hadolint", "2.17.0", "Dockerfile", "hadolint --failure-threshold warning Dockerfile");
    }
    if facts.shell_scripts {
        let command = "git ls-files -z '*.sh' | xargs -0 -r shellcheck --severity=warning";
        add("shellcheck", "0.12.0", "Scripts de shell", command);
    }
    if facts.workflows {
        add("actionlint", "1.7.12", "Workflows", "actionlint -ignore 'shellcheck reported issue.+:(info|style):'");
    }
    if !facts.terraform_dirs.is_empty() {
        add("trivy", "0.77.0", "Infraestructura insegura", "trivy config --severity CRITICAL,HIGH --exit-code 1 .");
    }
    if steps.is_empty() {
        return;
    }
    proposal.add(
        "revision-estatica",
        json!({ "name": "revision-estatica", "failFast": false, "tools": tools, "steps": steps }),
    );
}

pub fn sast(facts: &RepoFacts, proposal: &mut Proposal) {
    let mut rules = Vec::new();
    if facts.node.is_some() {
        rules.extend(["p/javascript", "p/typescript", "p/nodejs"]);
    }
    if facts.dotnet.is_some() {
        rules.push("p/csharp");
    }
    if rules.is_empty() {
        return proposal.omit("Análisis estático", "no hay código en un lenguaje reconocido");
    }
    rules.push("p/security-audit");
    let configs: String = rules.iter().map(|r| format!(" --config {r}")).collect();
    let command = format!("semgrep scan{configs} --metrics=off --error .");
    proposal.add("sast", json!({ "name": "sast", "image": SEMGREP, "steps": [step("Semgrep", command)] }));
}

pub fn image(facts: &RepoFacts, proposal: &mut Proposal) {
    if !facts.dockerfile {
        return proposal.omit("Imagen", "no hay Dockerfile en la raíz");
    }
    let action = |name: &str| json!({ "action": name, "params": { "image": IMAGE_NAME } });
    proposal.add(
        "imagen",
        json!({ "name": "imagen", "docker": true, "steps": [action("BuildImage"), action("ScanImage")] }),
    );
}

pub fn terraform(facts: &RepoFacts, proposal: &mut Proposal) {
    if facts.terraform_dirs.is_empty() {
        return;
    }
    let mut steps = vec![step("Formato", "terraform fmt -check -recursive .")];
    steps.extend(facts.terraform_dirs.iter().map(|dir| {
        let mut validate = step(
            &format!("Validar {dir}"),
            "terraform init -backend=false -input=false >/dev/null\nterraform validate",
        );
        validate["workingDirectory"] = json!(dir);
        validate
    }));
    proposal.add(
        "terraform",
        json!({ "name": "terraform", "failFast": false, "tools": { "terraform": "1.17.3" }, "steps": steps }),
    );
}
