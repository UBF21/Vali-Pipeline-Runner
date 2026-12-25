//! `init` y `templates`: proponer comprobaciones y escribirlas como pasos normales del spec.

use std::io::{IsTerminal, Write};
use std::path::Path;

use serde_json::{Value, json};
use vali_core::spec::PipelineSpec;
use vali_core::templates::{CATALOG, Proposal, RepoFacts, Template, propose, spec_json};
use vali_core::validate::{has_errors, validate};

use crate::detect::detect;
use crate::run::probe;
use crate::{Exit, Location};

const IGNORED: [&str; 2] = [".vali-pipeline/*.local.env", ".vali-pipeline/history.db*"];
/// Un secreto expuesto hay que rotarlo, no posponerlo.
const ALWAYS_BLOCK: &str = "secretos";

pub struct Options {
    pub yes: bool,
    pub force: bool,
    pub probe: bool,
}

pub fn init(location: &Location, options: &Options) -> Result<Exit, Exit> {
    let path = location.spec_path();
    if path.exists() && !options.force {
        eprintln!("Ya existe {}. Usa `templates add` para añadir, o --force para rehacerlo.", path.display());
        return Ok(Exit::Refused);
    }
    let facts = facts(&location.repo)?;
    let proposal = propose(&facts);
    let chosen = choose(&proposal, options.yes);
    let spec = spec_json(&facts, &chosen);
    save(&path, &spec)?;
    ignore_local_files(&location.repo)?;
    println!("Escrito {}", path.display());
    if options.probe {
        return try_out(location, &path, spec);
    }
    println!("Siguiente paso: `vali-pipeline run`. Revisa y haz commit del spec.");
    Ok(Exit::Success)
}

fn facts(repo: &Path) -> Result<RepoFacts, Exit> {
    detect(repo).map_err(|e| {
        eprintln!("{e}");
        Exit::NotReady
    })
}

fn choose(proposal: &Proposal, yes: bool) -> Vec<Template> {
    proposal.omitted.iter().for_each(|reason| println!("- No se añade. {reason}"));
    let interactive = !yes && std::io::stdin().is_terminal();
    let wanted = |t: &&Template| {
        println!("+ {}: {}", t.name, t.description);
        !interactive || confirm("  ¿Añadir?", true)
    };
    proposal.templates.iter().filter(wanted).cloned().collect()
}

fn confirm(question: &str, default: bool) -> bool {
    print!("{question} {} ", if default { "[S/n]" } else { "[s/N]" });
    let mut answer = String::new();
    if std::io::stdout().flush().is_err() || std::io::stdin().read_line(&mut answer).is_err() {
        return default;
    }
    match answer.trim().to_lowercase().as_str() {
        "" => default,
        other => other.starts_with('s') || other.starts_with('y'),
    }
}

/// Valida antes de escribir: `init` nunca deja un spec roto.
fn save(path: &Path, spec: &Value) -> Result<(), Exit> {
    let failed = |message: String| {
        eprintln!("{message}");
        Exit::InvalidSpec
    };
    let text = serde_json::to_string_pretty(spec).map_err(|e| failed(e.to_string()))? + "\n";
    let parsed = PipelineSpec::from_json(&text).map_err(|e| failed(e.to_string()))?;
    let findings = validate(&parsed);
    findings.iter().for_each(|f| eprintln!("{f}"));
    if has_errors(&findings) || parsed.stages.is_empty() {
        return Err(failed("no se escribe un spec que no es válido".into()));
    }
    let write = || -> std::io::Result<()> {
        path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        std::fs::write(path, &text)
    };
    write().map_err(|e| failed(format!("{}: {e}", path.display())))
}

fn ignore_local_files(repo: &Path) -> Result<(), Exit> {
    let path = repo.join(".gitignore");
    let current = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(not_writable(&path, e)),
    };
    let missing: Vec<&str> = IGNORED.into_iter().filter(|line| !current.lines().any(|l| l.trim() == *line)).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let separator = if current.is_empty() || current.ends_with('\n') { "" } else { "\n" };
    std::fs::write(&path, format!("{current}{separator}{}\n", missing.join("\n"))).map_err(|e| not_writable(&path, e))
}

fn not_writable(path: &Path, error: std::io::Error) -> Exit {
    eprintln!("{}: {error}", path.display());
    Exit::NotReady
}

/// Ejecuta una vez y, para lo que ya fallaba, ofrece dejarlo solo informando.
fn try_out(location: &Location, path: &Path, mut spec: Value) -> Result<Exit, Exit> {
    let parsed = PipelineSpec::from_json(&spec.to_string()).map_err(|_| Exit::InvalidSpec)?;
    let report = probe(location, &parsed)?;
    if report.cancelled() {
        return Ok(Exit::Cancelled);
    }
    let failed: Vec<&str> =
        report.stages.iter().filter(|s| !s.status.allows_dependents()).map(|s| s.name.as_str()).collect();
    if failed.is_empty() {
        return Ok(Exit::Success);
    }
    let interactive = std::io::stdin().is_terminal();
    let relaxed: Vec<&str> = failed
        .iter()
        .copied()
        .filter(|name| *name != ALWAYS_BLOCK && interactive)
        .filter(|name| confirm(&format!("'{name}' ya falla. ¿Dejarlo solo informando?"), false))
        .collect();
    for stage in spec["stages"].as_array_mut().into_iter().flatten() {
        if stage["name"].as_str().is_some_and(|name| relaxed.contains(&name)) {
            stage["mode"] = json!("report");
        }
    }
    save(path, &spec)?;
    println!("Fallan ahora: {}. Quedan solo informando: {}.", failed.join(", "), relaxed.len());
    Ok(Exit::PipelineFailed)
}

pub fn list(repo: &Path) -> Result<Exit, Exit> {
    let proposal = propose(&facts(repo)?);
    for (name, description) in CATALOG {
        let applies = proposal.templates.iter().any(|t| t.name == name);
        println!("{} {name}: {description}", if applies { "+" } else { "-" });
    }
    println!("`+` aplica a este repo; añádela con `vali-pipeline templates add <nombre>`.");
    Ok(Exit::Success)
}

pub fn add(location: &Location, name: &str) -> Result<Exit, Exit> {
    let facts = facts(&location.repo)?;
    let proposal = propose(&facts);
    let Some(template) = proposal.templates.into_iter().find(|t| t.name == name) else {
        eprintln!("'{name}' no aplica a este repo. Mira `vali-pipeline templates list`.");
        return Ok(Exit::Refused);
    };
    let path = location.spec_path();
    let current = std::fs::read_to_string(&path).map_err(|e| not_writable(&path, e))?;
    let mut spec: Value = serde_json::from_str(&current).map_err(|e| {
        eprintln!("{}: {e}", path.display());
        Exit::InvalidSpec
    })?;
    merge(&mut spec, spec_json(&facts, std::slice::from_ref(&template)));
    save(&path, &spec)?;
    println!("Añadida {name}.");
    Ok(Exit::Success)
}

/// Añade el stage y lo que necesite, sin tocar lo que ya había.
fn merge(spec: &mut Value, addition: Value) {
    if let Some(stages) = spec["stages"].as_array_mut() {
        stages.extend(addition["stages"].as_array().into_iter().flatten().cloned());
    }
    for (tool, version) in addition["tools"].as_object().into_iter().flatten() {
        if spec["tools"][tool].is_null() {
            spec["tools"][tool] = version.clone();
        }
    }
    if spec["images"].as_array().is_none_or(Vec::is_empty) && !addition["images"].is_null() {
        spec["images"] = addition["images"].clone();
    }
}
