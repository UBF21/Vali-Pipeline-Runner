//! V01 (nombres únicos) y V19 (nombres y rutas seguros: acaban en argumentos de Docker y rutas del contenedor).

use std::collections::HashSet;

use super::{Finding, Rule};
use crate::spec::{PipelineSpec, Stage};

pub(super) fn check(spec: &PipelineSpec, out: &mut Vec<Finding>) {
    let groups: [(&str, Vec<&str>); 4] = [
        ("stage", spec.stages.iter().map(|s| s.name.as_str()).collect()),
        ("environment", spec.environments.iter().map(|e| e.name.as_str()).collect()),
        ("imagen", spec.images.iter().map(|i| i.name.as_str()).collect()),
        ("secreto", spec.secrets.iter().map(|s| s.name.as_str()).collect()),
    ];
    for (kind, names) in groups {
        unique(kind, &names, out);
        names.iter().for_each(|n| simple(kind, n, out));
    }
    let artifacts: Vec<&str> = spec.stages.iter().flat_map(|s| &s.produces).map(|a| a.name.as_str()).collect();
    unique("artefacto", &artifacts, out);
    spec.tools.keys().for_each(|t| tool(t, out));
    for image in &spec.images {
        path("context", &image.context, out);
        path("dockerfile", &image.dockerfile, out);
    }
    if let Some(infra) = &spec.infra {
        path("infra.root", &infra.root, out);
        path("infra.dir", &infra.dir, out);
    }
    spec.stages.iter().for_each(|s| check_stage(s, out));
}

fn check_stage(stage: &Stage, out: &mut Vec<Finding>) {
    stage.tools.keys().for_each(|t| tool(t, out));
    let services: Vec<&str> = stage.services.iter().map(|s| s.name.as_str()).collect();
    unique("servicio", &services, out);
    services.iter().for_each(|n| simple("servicio", n, out));
    for artifact in &stage.produces {
        simple("artefacto", &artifact.name, out);
        path("artefacto", &artifact.path, out);
    }
    for step in &stage.steps {
        if let Some(dir) = &step.working_directory {
            path("workingDirectory", dir, out);
        }
        step.env.keys().for_each(|n| simple("variable", n, out));
    }
}

fn unique(kind: &str, names: &[&str], out: &mut Vec<Finding>) {
    let mut seen = HashSet::new();
    for name in names.iter().filter(|n| !seen.insert(**n)) {
        out.push(Finding::error(Rule::V01, format!("{kind} repetido: '{name}'")));
    }
}

fn simple(kind: &str, name: &str, out: &mut Vec<Finding>) {
    let starts_well = name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    if !starts_well || !name.chars().all(valid) {
        let message = format!("{kind} '{name}': usa solo letras sin tilde, números, '-', '_' y '.'");
        out.push(Finding::error(Rule::V19, message));
    }
}

fn tool(name: &str, out: &mut Vec<Finding>) {
    let starts_well = name.starts_with(|c: char| c.is_ascii_alphanumeric());
    let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':');
    if !starts_well || !name.chars().all(valid) {
        out.push(Finding::error(Rule::V19, format!("herramienta con nombre no válido: '{name}'")));
    }
}

fn path(kind: &str, value: &str, out: &mut Vec<Finding>) {
    let absolute = value.starts_with('/') || value.contains(':');
    let escapes = value.split('/').any(|part| part == "..");
    if value.is_empty() || value.starts_with('-') || value.contains('\\') || absolute || escapes {
        let message = format!("{kind} '{value}': debe ser una ruta relativa dentro del repo, con '/'");
        out.push(Finding::error(Rule::V19, message));
    }
}
