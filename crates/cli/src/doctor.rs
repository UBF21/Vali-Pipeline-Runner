//! Diagnóstico: cada comprobación se muestra por separado y dice cómo arreglar lo que falta.

use std::path::Path;
use std::process::Command;

use vali_core::spec::PipelineSpec;
use vali_core::templates::propose;
use vali_dialect_github::GhCli;
use vali_execution_docker::check_daemon;

use crate::detect::detect;
use crate::{Exit, load_spec, protection};

const GIB: u64 = 1024 * 1024 * 1024;
const MIN_DISK_GIB: u64 = 5;
const LOW_DISK_GIB: u64 = 20;

enum Check {
    Ok(String),
    Warning(String),
    Fail(String),
}

pub fn run(repo: &Path, spec: &Path) -> Exit {
    let checks: [(&str, Check); 7] = [
        ("Repositorio", repository(repo)),
        ("Plataforma", platform(repo)),
        ("Docker", docker()),
        ("Disco", disk(repo)),
        ("Spec", spec_file(spec)),
        ("Plantillas", coverage(repo, spec)),
        ("Protección de ramas", branch_protection(repo, spec)),
    ];
    let mut ready = true;
    for (name, check) in checks {
        let (icon, text) = match check {
            Check::Ok(text) => ("✓", text),
            Check::Warning(text) => ("!", text),
            Check::Fail(text) => {
                ready = false;
                ("✗", text)
            }
        };
        println!("{icon} {name}: {text}");
    }
    if ready { Exit::Success } else { Exit::NotReady }
}

fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git").arg("-C").arg(repo).args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn repository(repo: &Path) -> Check {
    match git(repo, &["rev-parse", "--short", "--verify", "HEAD"]) {
        Some(sha) => Check::Ok(format!("commit {sha}")),
        None => Check::Fail("no es un repo git con al menos un commit, o git no está instalado".into()),
    }
}

fn platform(repo: &Path) -> Check {
    let Some(url) = git(repo, &["remote", "get-url", "origin"]) else {
        return Check::Warning("sin remoto `origin`; se puede ejecutar en local igualmente".into());
    };
    let known = [("github.com", "GitHub"), ("gitlab.com", "GitLab"), ("bitbucket.org", "Bitbucket")];
    match known.iter().find(|(host, _)| url.contains(host)) {
        Some((_, name)) => Check::Ok((*name).into()),
        // La URL no se imprime: puede llevar credenciales
        None => Check::Warning("el remoto `origin` no es GitHub, GitLab ni Bitbucket".into()),
    }
}

fn docker() -> Check {
    match check_daemon() {
        Ok(version) => Check::Ok(format!("versión {version}")),
        Err(e) => Check::Fail(e.to_string()),
    }
}

fn disk(repo: &Path) -> Check {
    match fs4::available_space(repo).map(|bytes| bytes / GIB) {
        Ok(free) if free < MIN_DISK_GIB => Check::Fail(format!("quedan {free} GB; hacen falta {MIN_DISK_GIB}")),
        Ok(free) if free < LOW_DISK_GIB => Check::Warning(format!("quedan {free} GB; las imágenes ocupan varios")),
        Ok(free) => Check::Ok(format!("{free} GB libres")),
        Err(e) => Check::Warning(format!("no se pudo medir: {e}")),
    }
}

fn spec_file(path: &Path) -> Check {
    if !path.exists() {
        return Check::Fail(format!("no existe {}", path.display()));
    }
    match load_spec(path) {
        Ok(_) => Check::Ok("válido".into()),
        Err(_) => Check::Fail("tiene los errores indicados arriba".into()),
    }
}

/// Solo avisa: sin GitHub, sin `gh` o sin permisos, el resto funciona igual.
fn branch_protection(repo: &Path, spec: &Path) -> Check {
    let is_github = git(repo, &["remote", "get-url", "origin"]).is_some_and(|url| url.contains("github.com"));
    let spec = std::fs::read_to_string(spec).ok().and_then(|text| PipelineSpec::from_json(&text).ok());
    let (true, Some(spec)) = (is_github, spec) else { return Check::Ok("no aplica".into()) };
    match protection::warnings(&GhCli { repo: repo.to_owned() }, &spec) {
        Ok(warnings) if warnings.is_empty() => Check::Ok("concuerda con el modo de CI".into()),
        Ok(warnings) => Check::Warning(warnings.join("; ")),
        Err(e) => Check::Warning(format!("no se pudo consultar: {e}")),
    }
}

/// Solo compara si el spec salió de plantillas: en uno escrito a mano no hay con qué.
fn coverage(repo: &Path, spec: &Path) -> Check {
    let spec = std::fs::read_to_string(spec).ok().and_then(|text| PipelineSpec::from_json(&text).ok());
    let used: Vec<String> = spec.iter().flat_map(|s| &s.stages).filter_map(|s| s.template.clone()).collect();
    let (false, Ok(facts)) = (used.is_empty(), detect(repo)) else { return Check::Ok("no aplica".into()) };
    let missing: Vec<&str> = propose(&facts)
        .templates
        .iter()
        .map(|t| t.name)
        .filter(|name| !used.iter().any(|u| u.split('@').next() == Some(*name)))
        .collect();
    if missing.is_empty() {
        return Check::Ok("cubren lo que hay en el repo".into());
    }
    Check::Warning(format!("sin cubrir: {} (`templates add <nombre>`)", missing.join(", ")))
}
