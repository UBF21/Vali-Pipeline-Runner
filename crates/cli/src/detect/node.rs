use serde_json::Value;
use vali_core::templates::{NodeFacts, PackageManager};

use super::Repo;

const DEFAULT_NODE: u32 = 24;
/// Un rango que admite versiones más viejas que esta no dice cuál usar.
const OLDEST_NODE: u32 = 18;

const LOCKS: [(&str, PackageManager, &str); 5] = [
    ("bun.lock", PackageManager::Bun, "bun"),
    ("bun.lockb", PackageManager::Bun, "bun"),
    ("pnpm-lock.yaml", PackageManager::Pnpm, "pnpm"),
    ("yarn.lock", PackageManager::Yarn, "yarn"),
    ("package-lock.json", PackageManager::Npm, "npm"),
];

pub(super) fn detect(repo: &Repo) -> Result<Option<NodeFacts>, String> {
    if !repo.has("package.json") {
        return Ok(None);
    }
    let text = repo.read("package.json").ok_or("no se pudo leer package.json")?;
    let package: Value = serde_json::from_str(&text).map_err(|e| format!("package.json no es válido: {e}"))?;
    let lock = LOCKS.iter().find(|(file, ..)| repo.has(file));
    let dependencies = |key: &str| package[key].as_object().into_iter().flatten();
    let all = || dependencies("dependencies").chain(dependencies("devDependencies"));
    let tsconfig = repo.read("tsconfig.json").unwrap_or_default();
    Ok(Some(NodeFacts {
        manager: lock.map(|(_, manager, _)| *manager).unwrap_or_default(),
        manager_version: lock.and_then(|(.., name)| manager_version(package["packageManager"].as_str()?, name)),
        node_version: node_version(repo, &package),
        scripts: scripts(&package),
        has_tests: repo.any(is_test_file),
        has_tsconfig: repo.has("tsconfig.json") && all().any(|(name, _)| name == "typescript"),
        tsconfig_references: tsconfig.contains("\"references\""),
        has_lockfile: lock.is_some(),
        // OSV no lee `bun.lockb` y falla si el lockfile no tiene paquetes
        auditable: lock.is_some_and(|(file, ..)| *file != "bun.lockb") && all().next().is_some(),
    }))
}

/// El script que crea `npm init` cuenta como «no hay».
fn scripts(package: &Value) -> Vec<String> {
    let all = package["scripts"].as_object().into_iter().flatten();
    all.filter(|(_, command)| !command.as_str().unwrap_or_default().contains("no test specified"))
        .map(|(name, _)| name.clone())
        .collect()
}

/// `pnpm@9.1.0+sha512...` → `9.1.0`, solo si es el gestor del lockfile.
fn manager_version(field: &str, manager: &str) -> Option<String> {
    let version = field.strip_prefix(manager)?.strip_prefix('@')?.split('+').next()?;
    version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).then(|| version.to_owned())
}

fn node_version(repo: &Repo, package: &Value) -> String {
    let pinned = repo.read(".nvmrc").and_then(|text| major(&text));
    let range = || package["engines"]["node"].as_str().and_then(from_range);
    pinned.or_else(range).unwrap_or(DEFAULT_NODE).to_string()
}

fn from_range(range: &str) -> Option<u32> {
    let highest = range.split("||").flat_map(str::split_whitespace).filter(|p| !p.starts_with('<')).filter_map(major);
    let highest = highest.max()?;
    // `>=18` sin techo admite la versión actual
    let open = range.contains('>') && !range.contains('<');
    let chosen = if open { highest.max(DEFAULT_NODE) } else { highest };
    (chosen >= OLDEST_NODE).then_some(chosen)
}

fn major(text: &str) -> Option<u32> {
    let digits: String = text.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn is_test_file(path: &str) -> bool {
    let code = [".js", ".mjs", ".cjs", ".ts", ".tsx", ".jsx", ".mts"].iter().any(|e| path.ends_with(e));
    let named = [".test.", ".spec."].iter().any(|mark| path.contains(mark));
    let placed = path.split('/').rev().skip(1).any(|dir| matches!(dir, "test" | "tests" | "__tests__"));
    code && (named || placed)
}
