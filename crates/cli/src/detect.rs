//! Lee el repo para saber qué hay. Solo cuentan los archivos que git conoce: así no entra `node_modules`.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use serde_json::Value;
use vali_core::templates::{DotnetFacts, NodeFacts, PackageManager, RepoFacts};

const DEFAULT_NODE: &str = "24";
const DEFAULT_DOTNET: &str = "10";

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
    let listed = git(root, &["ls-files"]).ok_or("no es un repo git, o git no está instalado")?;
    let repo = Repo { root, files: listed.lines().map(str::to_owned).collect() };
    Ok(RepoFacts {
        name: name(root),
        branch: branch(root),
        node: node(&repo)?,
        dotnet: dotnet(&repo),
        dockerfile: repo.has("Dockerfile"),
        shell_scripts: repo.any(|f| f.ends_with(".sh")),
        workflows: repo.any(|f| f.starts_with(".github/workflows/") && !f.ends_with("/vali-pipeline.yml")),
        terraform_dirs: terraform_dirs(&repo.files),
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

fn branch(root: &Path) -> String {
    let default = git(root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]);
    let default = default.as_deref().and_then(|b| b.strip_prefix("origin/")).map(str::to_owned);
    default.or_else(|| git(root, &["branch", "--show-current"]).filter(|b| !b.is_empty())).unwrap_or("main".into())
}

fn node(repo: &Repo) -> Result<Option<NodeFacts>, String> {
    if !repo.has("package.json") {
        return Ok(None);
    }
    let text = repo.read("package.json").ok_or("no se pudo leer package.json")?;
    let package: Value = serde_json::from_str(&text).map_err(|e| format!("package.json no es válido: {e}"))?;
    let locks = [
        ("bun.lock", PackageManager::Bun),
        ("bun.lockb", PackageManager::Bun),
        ("pnpm-lock.yaml", PackageManager::Pnpm),
        ("yarn.lock", PackageManager::Yarn),
        ("package-lock.json", PackageManager::Npm),
    ];
    let lock = locks.iter().find(|(file, _)| repo.has(file));
    let typescript = ["dependencies", "devDependencies"].iter().any(|k| !package[k]["typescript"].is_null());
    Ok(Some(NodeFacts {
        manager: lock.map(|(_, manager)| *manager).unwrap_or_default(),
        manager_version: package["packageManager"].as_str().and_then(manager_version),
        node_version: node_version(repo, &package),
        scripts: scripts(&package),
        has_tests: repo.any(is_test_file),
        has_tsconfig: repo.has("tsconfig.json") && typescript,
        has_lockfile: lock.is_some(),
    }))
}

/// El script que crea `npm init` cuenta como «no hay».
fn scripts(package: &Value) -> Vec<String> {
    let all = package["scripts"].as_object().into_iter().flatten();
    all.filter(|(_, command)| !command.as_str().unwrap_or_default().contains("no test specified"))
        .map(|(name, _)| name.clone())
        .collect()
}

/// `pnpm@9.1.0+sha512...` → `9.1.0`.
fn manager_version(field: &str) -> Option<String> {
    let version = field.split_once('@')?.1.split('+').next()?;
    version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).then(|| version.to_owned())
}

fn node_version(repo: &Repo, package: &Value) -> String {
    let declared = repo.read(".nvmrc").or_else(|| package["engines"]["node"].as_str().map(str::to_owned));
    declared.and_then(|text| first_number(&text)).unwrap_or_else(|| DEFAULT_NODE.into())
}

fn first_number(text: &str) -> Option<String> {
    let digits: String = text.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

fn is_test_file(path: &str) -> bool {
    let code = [".js", ".mjs", ".cjs", ".ts", ".tsx", ".jsx", ".mts"].iter().any(|e| path.ends_with(e));
    let named = [".test.", ".spec."].iter().any(|mark| path.contains(mark));
    let placed = path.split('/').rev().skip(1).any(|dir| matches!(dir, "test" | "tests" | "__tests__"));
    code && (named || placed)
}

fn dotnet(repo: &Repo) -> Option<DotnetFacts> {
    let projects: Vec<&String> = repo.files.iter().filter(|f| f.ends_with(".csproj")).collect();
    let solution = repo.files.iter().find(|f| !f.contains('/') && (f.ends_with(".sln") || f.ends_with(".slnx")));
    if projects.is_empty() && solution.is_none() {
        return None;
    }
    let contents: Vec<String> = projects.iter().filter_map(|p| repo.read(p)).collect();
    let sdk = repo.read("global.json").and_then(|text| {
        let value: Value = serde_json::from_str(&text).ok()?;
        first_number(value["sdk"]["version"].as_str()?)
    });
    let framework = contents.iter().find_map(|c| first_number(c.split("<TargetFramework").nth(1)?.split("</").next()?));
    Some(DotnetFacts {
        version: sdk.or(framework).unwrap_or_else(|| DEFAULT_DOTNET.into()),
        has_tests: contents.iter().any(|c| c.contains("Microsoft.NET.Test.Sdk")),
        has_editorconfig: repo.has(".editorconfig"),
        // Sin solución y con un único proyecto en una subcarpeta, `dotnet` no lo encontraría solo
        solution: solution.or_else(|| projects.first().copied().filter(|_| projects.len() == 1)).cloned(),
    })
}

/// Las carpetas que se validan por sí solas; los módulos se validan desde quien los usa.
fn terraform_dirs(files: &[String]) -> Vec<String> {
    let dirs: BTreeSet<String> = files
        .iter()
        .filter(|f| f.ends_with(".tf"))
        .map(|f| f.rsplit_once('/').map_or(".", |(dir, _)| dir).to_owned())
        .filter(|dir| !dir.split('/').any(|part| part == "modules"))
        .collect();
    dirs.into_iter().collect()
}
