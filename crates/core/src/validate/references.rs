//! Lo que un stage nombra debe existir: V04-V06 (secretos y variables), V13 (montajes), V14 (state) y V15 (imágenes).

use std::collections::HashSet;

use super::{Finding, Rule};
use crate::spec::{Action, EnvValue, PipelineSpec, Stage, StateKind, Step};

pub(super) fn check(spec: &PipelineSpec, out: &mut Vec<Finding>) {
    let mut used_secrets = HashSet::new();
    for stage in &spec.stages {
        for value in env_values(stage) {
            match value {
                EnvValue::Secret(name) => {
                    used_secrets.insert(name.as_str());
                    secret(spec, stage, name, out);
                }
                EnvValue::Var(name) => variable(spec, stage, name, out),
                EnvValue::Value(_) => {}
            }
        }
        for step in &stage.steps {
            bind_mount(stage, step, out);
            if let Some(action) = step.action {
                image(spec, stage, step, action, out);
                state(spec, stage, action, out);
            }
        }
    }
    for unused in spec.secrets.iter().filter(|s| !used_secrets.contains(s.name.as_str())) {
        out.push(Finding::warning(Rule::V05, format!("el secreto '{}' no se usa", unused.name)));
    }
}

fn env_values(stage: &Stage) -> impl Iterator<Item = &EnvValue> {
    let steps = stage.steps.iter().flat_map(|s| s.env.values());
    steps.chain(stage.services.iter().flat_map(|s| s.env.values()))
}

fn secret(spec: &PipelineSpec, stage: &Stage, name: &str, out: &mut Vec<Finding>) {
    if !spec.secrets.iter().any(|s| s.name == name) {
        out.push(Finding::error(Rule::V04, format!("'{}' usa el secreto '{name}', sin declarar", stage.name)));
    }
}

fn variable(spec: &PipelineSpec, stage: &Stage, name: &str, out: &mut Vec<Finding>) {
    if spec.environments.is_empty() {
        let message = format!("'{}' usa la variable '{name}', pero no hay environments", stage.name);
        out.push(Finding::error(Rule::V06, message));
    }
    for environment in spec.environments.iter().filter(|e| !e.variables.contains_key(name)) {
        let message = format!("'{}' usa la variable '{name}', que falta en '{}'", stage.name, environment.name);
        out.push(Finding::error(Rule::V06, message));
    }
}

/// Desde dentro de un stage, Docker resuelve la ruta en el anfitrión y monta una carpeta vacía sin avisar.
fn bind_mount(stage: &Stage, step: &Step, out: &mut Vec<Finding>) {
    let Some(command) = &step.run else { return };
    let words: Vec<&str> = command.split_whitespace().collect();
    // Cubre `docker run`, `docker container run` y `docker compose run`
    let runs_docker = words.contains(&"docker") && words.iter().any(|w| matches!(*w, "run" | "create"));
    let is_mount = |word: &&str| {
        let attached = word.starts_with("-v") && (word.len() == 2 || word.contains(':'));
        attached || word.starts_with("--volume") || word.starts_with("--mount") || word.contains("type=bind")
    };
    if runs_docker && words.iter().any(is_mount) {
        let message = format!(
            "'{}': un `docker run` con montaje dentro de un stage recibe una carpeta vacía; usa `image` en el stage",
            stage.name
        );
        out.push(Finding::error(Rule::V13, message));
    }
}

fn image(spec: &PipelineSpec, stage: &Stage, step: &Step, action: Action, out: &mut Vec<Finding>) {
    if action.needs_docker() && !stage.docker {
        out.push(Finding::error(Rule::V15, format!("'{}': {action:?} necesita `docker: true`", stage.name)));
    }
    let known = step.params.image.as_deref().is_some_and(|name| spec.image(name).is_some());
    if action.needs_image() && !known {
        let message = format!("'{}': {action:?} necesita en `params.image` una imagen declarada", stage.name);
        out.push(Finding::error(Rule::V15, message));
    }
}

fn state(spec: &PipelineSpec, stage: &Stage, action: Action, out: &mut Vec<Finding>) {
    let uses_terraform = matches!(action, Action::TerraformValidate | Action::TerraformPlan | Action::TerraformApply);
    match &spec.infra {
        None if uses_terraform => {
            out.push(Finding::error(Rule::V14, format!("'{}': {action:?} necesita `infra`", stage.name)));
        }
        Some(infra) if action == Action::TerraformApply && infra.state.kind == StateKind::Local => {
            out.push(Finding::error(Rule::V14, format!("'{}': aplicar exige state remoto", stage.name)));
        }
        _ => {}
    }
}
