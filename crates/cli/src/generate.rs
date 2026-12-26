//! `generate`: escribe los archivos del proveedor. Con `--check`, solo dice si están al día.

use std::path::{Path, PathBuf};

use clap::ValueEnum;
use vali_core::ports::{DialectError, PipelineDialect, Rendered, RenderedFile};
use vali_core::spec::PipelineSpec;
use vali_dialect_github::{GENERATED_DIR, GithubActions, HEADER, WORKFLOW};
use vali_dialect_gitlab::{GitlabCi, PIPELINE};

use crate::Exit;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Provider {
    Github,
    Gitlab,
}

impl Provider {
    fn main_file(self) -> &'static str {
        match self {
            Self::Github => WORKFLOW,
            Self::Gitlab => PIPELINE,
        }
    }

    fn dialect(self) -> &'static dyn PipelineDialect {
        match self {
            Self::Github => &GithubActions,
            Self::Gitlab => &GitlabCi,
        }
    }
}

/// Los proveedores que el repo ya usa más el pedido; sin ninguno, GitHub.
fn selected(repo: &Path, requested: Option<Provider>) -> Vec<Provider> {
    let used = |p: &Provider| Some(*p) == requested || is_generated(&repo.join(p.main_file()));
    let found: Vec<Provider> = [Provider::Github, Provider::Gitlab].into_iter().filter(used).collect();
    if found.is_empty() { vec![Provider::Github] } else { found }
}

/// Los archivos de todos juntos: comparten los scripts y ninguno puede borrar los del otro.
fn render(spec: &PipelineSpec, providers: &[Provider]) -> Result<Rendered, DialectError> {
    let mut all = Rendered { files: Vec::new(), omitted: Vec::new() };
    for provider in providers {
        let rendered = provider.dialect().render(spec)?;
        for file in rendered.files {
            if !all.files.iter().any(|f| f.path == file.path) {
                all.files.push(file);
            }
        }
        for stage in rendered.omitted {
            if !all.omitted.iter().any(|o| o.stage == stage.stage) {
                all.omitted.push(stage);
            }
        }
    }
    Ok(all)
}

pub fn run(repo: &Path, spec: &PipelineSpec, check: bool, provider: Option<Provider>) -> Result<Exit, Exit> {
    let rendered = render(spec, &selected(repo, provider)).map_err(|e| {
        eprintln!("{e}");
        Exit::InvalidSpec
    })?;
    rendered.omitted.iter().for_each(|o| println!("- {}: no se genera, {}", o.stage, o.reason));
    let stale = stale(repo, &rendered.files);
    if check {
        return Ok(verify(repo, &rendered.files, &stale));
    }
    write(repo, &rendered.files, &stale).map_err(|e| {
        eprintln!("{e}");
        Exit::NotReady
    })?;
    println!("Generados {} archivos; borrados {} que sobraban.", rendered.files.len(), stale.len());
    Ok(Exit::Success)
}

/// Si el repo tiene archivos generados, debe corresponder al spec: local y nube no pueden divergir.
pub fn is_current(repo: &Path, spec: &PipelineSpec) -> bool {
    if !repo.join(GENERATED_DIR).exists() {
        return true;
    }
    render(spec, &selected(repo, None))
        .is_ok_and(|r| outdated(repo, &r.files).is_empty() && stale(repo, &r.files).is_empty())
}

fn outdated<'a>(repo: &Path, files: &'a [RenderedFile]) -> Vec<&'a str> {
    // Git puede haber puesto CRLF en la carpeta; eso no es un cambio
    let current = |f: &&RenderedFile| {
        std::fs::read_to_string(repo.join(&f.path)).is_ok_and(|text| text.replace("\r\n", "\n") == f.content)
    };
    files.iter().filter(|f| !current(f)).map(|f| f.path.as_str()).collect()
}

fn verify(repo: &Path, files: &[RenderedFile], stale: &[PathBuf]) -> Exit {
    let outdated = outdated(repo, files);
    outdated.iter().for_each(|path| println!("desactualizado: {path}"));
    stale.iter().for_each(|path| println!("sobra: {}", path.display()));
    if outdated.is_empty() && stale.is_empty() {
        println!("Los archivos generados corresponden al spec.");
        return Exit::Success;
    }
    println!("Ejecuta `vali-pipeline generate` y haz commit.");
    Exit::PipelineFailed
}

fn write(repo: &Path, files: &[RenderedFile], stale: &[PathBuf]) -> Result<(), String> {
    let failed = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    // Un archivo ajeno con el mismo nombre no se pisa
    if let Some(file) = files.iter().find(|f| is_foreign(&repo.join(&f.path))) {
        return Err(format!("{} existe y no lo generó vali-pipeline; muévelo antes", file.path));
    }
    // Antes de escribir: en Windows, renombrar solo mayúsculas dejaba el script nuevo en la lista de sobrantes
    for path in stale {
        std::fs::remove_file(path).map_err(|e| failed(path, e))?;
        // Solo se quita si quedó vacía
        let _ = path.parent().map(std::fs::remove_dir);
    }
    for file in files {
        let path = repo.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| failed(parent, e))?;
        }
        std::fs::write(&path, &file.content).map_err(|e| failed(&path, e))?;
    }
    Ok(())
}

fn is_generated(path: &Path) -> bool {
    path.exists() && !is_foreign(path)
}

/// Existe y no lleva nuestra cabecera. Si no se puede leer, también es ajeno.
fn is_foreign(path: &Path) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => !bytes.starts_with(HEADER.as_bytes()),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Scripts generados antes que ya no corresponden a ningún paso.
fn stale(repo: &Path, files: &[RenderedFile]) -> Vec<PathBuf> {
    let wanted: Vec<PathBuf> = files.iter().map(|f| repo.join(&f.path)).collect();
    let mut found = list_files(&repo.join(GENERATED_DIR));
    found.retain(|path| !wanted.contains(path) && !is_foreign(path));
    found
}

/// Recursivo y sin seguir enlaces: nada fuera de la carpeta se toca.
fn list_files(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .flat_map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => list_files(&entry.path()),
            Ok(kind) if kind.is_file() => vec![entry.path()],
            _ => Vec::new(),
        })
        .collect()
}
