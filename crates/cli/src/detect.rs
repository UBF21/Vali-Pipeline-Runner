//! Lee el repo para saber qué hay. Solo cuentan los archivos que git conoce: así no entra `node_modules`.

mod dotnet;
mod node;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use vali_core::templates::RepoFacts;

struct Repo<'a> {
    root: &'a Path,
    files: Vec<String>,
}

impl Repo<'_> {
    fn has(&self, path: &str) -> bool {
        self.files.iter().any(|f| f == path)
    }

    fn any(&self, test: impl Fn(&str) -> bool) -> bool {
        self.files.iter().any(|f| test(f))
    }

    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join(path)).ok()
    }
}

pub fn detect(root: &Path) -> Result<RepoFacts, String> {
    // El motor copia y ejecuta desde la raíz: detectar desde una subcarpeta daría pasos en el sitio equivocado
    let prefix = git(root, &["rev-parse", "--show-prefix"]).ok_or("no es un repo git, o git no está instalado")?;
    if !prefix.is_empty() {
        return Err(format!("ejecútalo en la raíz del repo, no en `{prefix}`"));
    }
    // `-z`: sin él, git escapa los nombres con tildes y no se reconocen
    let listed = git(root, &["ls-files", "-z"]).ok_or("git no pudo listar los archivos")?;
    let files = listed.split('\0').filter(|f| !f.is_empty()).map(str::to_owned).collect();
    let repo = Repo { root, files };
    Ok(RepoFacts {
        name: name(root),
        branch: branch(root),
        node: node::detect(&repo)?,
        dotnet: dotnet::detect(&repo),
        dockerfile: repo.has("Dockerfile"),
        shell_scripts: repo.any(|f| f.ends_with(".sh")),
        workflows: repo.any(|f| f.starts_with(".github/workflows/") && !f.ends_with("/vali-pipeline.yml")),
        terraform_dirs: terraform_dirs(&repo),
    })
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git").arg("-C").arg(root).args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// El nombre del remoto o de la carpeta, reducido a caracteres que el spec acepta.
fn name(root: &Path) -> String {
    let remote = git(root, &["remote", "get-url", "origin"]);
    let folder = std::path::absolute(root).ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
    let raw = remote.and_then(|url| url.rsplit(['/', ':']).next().map(str::to_owned)).or(folder).unwrap_or_default();
    let clean: String = raw
        .trim_end_matches(".git")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' })
        .collect();
    let clean = clean.trim_start_matches(['-', '.']);
    if clean.is_empty() { "proyecto".into() } else { clean.to_owned() }
}

/// La principal del remoto; si no se sabe, `main` o `master` antes que la rama en la que se esté.
fn branch(root: &Path) -> String {
    let remote = git(root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]);
    if let Some(name) = remote.as_deref().and_then(|b| b.strip_prefix("origin/")) {
        return name.to_owned();
    }
    let exists = |name: &&str| git(root, &["rev-parse", "--verify", "-q", &format!("refs/heads/{name}")]).is_some();
    let known = ["main", "master"].into_iter().find(exists).map(str::to_owned);
    let current = || git(root, &["branch", "--show-current"]).filter(|b| !b.is_empty());
    known.or_else(current).unwrap_or_else(|| "main".into())
}

/// Las carpetas que se validan por sí solas; los módulos se validan desde quien los usa.
fn terraform_dirs(repo: &Repo) -> Vec<String> {
    let folder = |f: &str| f.rsplit_once('/').map_or(".", |(dir, _)| dir).to_owned();
    let sources = || repo.files.iter().filter(|f| f.ends_with(".tf"));
    // Un módulo con alias de proveedor no se puede validar solo, esté donde esté
    let reusable: BTreeSet<String> = sources()
        .filter(|f| repo.read(f).is_some_and(|text| text.contains("configuration_aliases")))
        .map(|f| folder(f))
        .collect();
    let dirs: BTreeSet<String> = sources()
        .map(|f| folder(f))
        .filter(|dir| !reusable.contains(dir) && !dir.split('/').any(|part| part == "modules"))
        .collect();
    dirs.into_iter().collect()
}
