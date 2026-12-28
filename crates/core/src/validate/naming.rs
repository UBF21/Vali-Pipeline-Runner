//! V01 (nombres únicos) y V19 (nombres y rutas seguros: acaban en argumentos de Docker y rutas del contenedor).

use std::collections::HashSet;

use super::{Finding, Rule};
use crate::spec::{Environment, Identity, PipelineSpec, Registry, Stage, Target};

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
    spec.environments.iter().for_each(|e| server(e, out));
}

fn check_stage(stage: &Stage, out: &mut Vec<Finding>) {
    stage.tools.keys().for_each(|t| tool(t, out));
    let services: Vec<&str> = stage.services.iter().map(|s| s.name.as_str()).collect();
    unique("servicio", &services, out);
    services.iter().for_each(|n| simple("servicio", n, out));
    stage.services.iter().flat_map(|s| s.env.keys()).for_each(|n| simple("variable", n, out));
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

/// Los datos del servidor acaban en argumentos de `ssh`, de Docker y en rutas de la máquina remota.
fn server(environment: &Environment, out: &mut Vec<Finding>) {
    let mut reject = |message: &str| {
        out.push(Finding::error(Rule::V19, format!("'{}': {message}", environment.name)));
    };
    if let Identity::Ssh { host, user, host_key_fingerprint, key_path_variable, .. } = &environment.identity {
        let plain = |text: &str| {
            let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':');
            !text.is_empty() && !text.starts_with('-') && text.chars().all(valid)
        };
        if !plain(host) || !plain(user) || !plain(key_path_variable) {
            reject("host, user y keyPathVariable no admiten espacios ni símbolos");
        }
        if !host_key_fingerprint.starts_with("SHA256:") {
            reject("hostKeyFingerprint es la huella SHA256: del servidor");
        }
    }
    if let Target::SshCompose { remote_path, compose_file, service } = &environment.target {
        if !remote_path.starts_with('/') || remote_path.split('/').any(|part| part == "..") {
            reject("remotePath es una ruta absoluta del servidor");
        }
        let escapes = compose_file.split('/').any(|part| part == "..");
        if compose_file.is_empty() || compose_file.starts_with(['/', '-']) || escapes {
            reject("composeFile es una ruta relativa dentro del repo");
        }
        if service.is_empty() || service.starts_with('-') || service.contains(char::is_whitespace) {
            reject("service no es un nombre de servicio de compose");
        }
    }
    // Acaban en la ruta de la API y en el nombre del servidor del registro
    let segment = |text: &str| {
        let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '(' | ')');
        !text.is_empty() && !text.starts_with('.') && text.chars().all(valid)
    };
    if let (Identity::Azure { subscription_id, tenant_id, .. }, Registry::Acr { name, .. }) =
        (&environment.identity, &environment.registry)
    {
        let registry = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric());
        if !segment(subscription_id) || !segment(tenant_id) || !registry {
            reject("tenantId, subscriptionId y el nombre del registro no admiten espacios ni símbolos");
        }
    }
    if let Target::AzureContainerApp { resource_group, app, migration_job } = &environment.target
        && ![resource_group, app].into_iter().chain(migration_job).all(|n| segment(n))
    {
        reject("resourceGroup, app y migrationJob no admiten espacios ni símbolos");
    }
    // Con una sola no quedaría a cuál volver
    if matches!(environment.registry, Registry::SshTransfer { keep_versions } if keep_versions < 2) {
        reject("keepVersions es 2 como mínimo, para poder volver atrás");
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
