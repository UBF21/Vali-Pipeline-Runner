//! Lo que git sabe del commit de una corrida. Sin git o sin el commit, el historial se lee igual.

use std::path::Path;
use std::process::Command;

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct FileChange {
    pub path: String,
    pub added: u32,
    pub removed: u32,
}

fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    // Sin esto git devuelve las tildes escapadas y entre comillas
    command.args(["-c", "core.quotepath=false"]).arg("-C").arg(repo).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Sin ventana de consola detrás de la aplicación
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// La carpeta está dentro de un repo, pero no es su raíz.
pub(crate) fn is_subfolder(repo: &Path) -> bool {
    git(repo, &["rev-parse", "--show-prefix"]).is_some_and(|prefix| !prefix.trim().is_empty())
}

/// El commit viene de la base del repo: solo se acepta si es un hash.
fn is_hash(commit: &str) -> bool {
    !commit.is_empty() && commit.chars().all(|c| c.is_ascii_hexdigit())
}

#[derive(Debug, Serialize)]
pub struct Commit {
    pub commit: String,
    pub subject: String,
    pub author: String,
    pub at: i64,
}

/// Lo que `branch` tiene de más respecto de `from`.
/// `None` si no se puede comparar: no es lo mismo que no tener nada pendiente.
pub(crate) fn between(repo: &Path, from: &str, branch: &str, limit: usize) -> Option<Vec<Commit>> {
    // La rama viene del spec: no puede parecer una opción de git
    if !is_hash(from) || branch.starts_with('-') {
        return None;
    }
    let limit = format!("--max-count={limit}");
    let log = |to: &str| {
        let range = format!("{from}..{to}");
        git(repo, &["log", &limit, "--format=%h%x00%s%x00%an%x00%at", &range, "--"])
    };
    // Se despliega lo del remoto: la rama local puede estar atrasada
    let text = log(&format!("origin/{branch}")).or_else(|| log(branch))?;
    let commit = |line: &str| {
        let mut parts = line.split('\0');
        Some(Commit {
            commit: parts.next()?.to_owned(),
            subject: parts.next()?.to_owned(),
            author: parts.next()?.to_owned(),
            at: parts.next()?.parse().ok()?,
        })
    };
    Some(text.lines().filter_map(commit).collect())
}

/// `commit` está contenido en `other`.
pub(crate) fn is_ancestor(repo: &Path, commit: &str, other: &str) -> bool {
    is_hash(commit) && is_hash(other) && git(repo, &["merge-base", "--is-ancestor", commit, other]).is_some()
}

/// Asunto y autor; vacíos si no se pueden leer.
pub(crate) fn describe(repo: &Path, commit: &str) -> (String, String) {
    let text = is_hash(commit).then(|| git(repo, &["log", "-1", "--format=%s%x00%an", commit, "--"])).flatten();
    let text = text.unwrap_or_default();
    let (subject, author) = text.trim_end().split_once('\0').unwrap_or_default();
    (subject.to_owned(), author.to_owned())
}

pub fn run_files(repo: &Path, commit: &str) -> Vec<FileChange> {
    if !is_hash(commit) {
        return Vec::new();
    }
    let text = git(repo, &["show", "--numstat", "--format=", commit, "--"]).unwrap_or_default();
    // Los binarios traen guiones en lugar de números
    let change = |line: &str| {
        let mut parts = line.splitn(3, '\t');
        let added = parts.next()?.parse().unwrap_or(0);
        let removed = parts.next()?.parse().unwrap_or(0);
        Some(FileChange { path: parts.next()?.to_owned(), added, removed })
    };
    text.lines().filter_map(change).collect()
}
