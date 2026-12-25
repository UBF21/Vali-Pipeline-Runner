use serde_json::Value;
use vali_core::templates::DotnetFacts;

use super::Repo;

const DEFAULT_SDK: u32 = 10;
/// El primer SDK que abre `.slnx`.
const SLNX_SDK: u32 = 9;
const TEST_SDK: &str = "Microsoft.NET.Test.Sdk";

pub(super) fn detect(repo: &Repo) -> Option<DotnetFacts> {
    let projects: Vec<&String> = repo.files.iter().filter(|f| f.ends_with(".csproj")).collect();
    let solutions: Vec<&String> = repo.files.iter().filter(|f| f.ends_with(".sln") || f.ends_with(".slnx")).collect();
    if projects.is_empty() && solutions.is_empty() {
        return None;
    }
    let target = target(&solutions, &projects);
    let listed = target.map(|path| repo.read(path).unwrap_or_default()).unwrap_or_default();
    // La solución nombra sus proyectos por ruta: basta con el nombre del archivo
    let covered = |project: &str| {
        let file = project.rsplit('/').next().unwrap_or(project);
        // Precedido por separador o comilla: `A.csproj` no es `BA.csproj`
        let named = ['/', '\\', '"'].iter().any(|before| listed.contains(&format!("{before}{file}")));
        target.is_some_and(|t| t == project) || named || listed.starts_with(file)
    };
    let tests: Vec<&&String> = projects.iter().filter(|p| repo.read(p).is_some_and(|c| c.contains(TEST_SDK))).collect();
    Some(DotnetFacts {
        version: version(repo, &projects, target),
        has_tests: tests.iter().any(|p| covered(p)),
        tests_outside: tests.iter().any(|p| !covered(p)),
        has_editorconfig: repo.has(".editorconfig"),
        ambiguous: target.is_none(),
        solution: target.cloned(),
    })
}

/// La solución de la raíz, la única que haya o el único proyecto.
fn target<'a>(solutions: &[&'a String], projects: &[&'a String]) -> Option<&'a String> {
    let root = solutions.iter().find(|s| !s.contains('/'));
    let only = |list: &[&'a String]| (list.len() == 1).then(|| list[0]);
    root.copied().or_else(|| only(solutions)).or_else(|| only(projects).filter(|_| solutions.is_empty()))
}

/// La de `global.json` tal cual; si no, el mayor framework moderno declarado.
fn version(repo: &Repo, projects: &[&String], target: Option<&String>) -> String {
    let pinned = repo.read("global.json").and_then(|text| {
        let value: Value = serde_json::from_str(&text).ok()?;
        value["sdk"]["version"].as_str().map(str::to_owned)
    });
    if let Some(version) = pinned.filter(|v| v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))) {
        return version;
    }
    let files = projects.iter().map(|p| p.as_str()).chain(["Directory.Build.props"]);
    let highest = files.filter_map(|f| repo.read(f)).filter_map(|text| highest_framework(&text)).max();
    let needs_new = target.is_some_and(|t| t.ends_with(".slnx"));
    let version = highest.unwrap_or(DEFAULT_SDK);
    if needs_new && version < SLNX_SDK { DEFAULT_SDK } else { version }.to_string()
}

/// `net8.0;net9.0` → 9. `netstandard2.0` y `net48` no dicen qué SDK usar.
fn highest_framework(project: &str) -> Option<u32> {
    let values = project.split("<TargetFramework").skip(1).filter_map(|rest| rest.split('>').nth(1)?.split('<').next());
    let modern = |name: &str| {
        let version = name.trim().strip_prefix("netcoreapp").or_else(|| name.trim().strip_prefix("net"))?;
        version.split_once('.')?.0.parse::<u32>().ok()
    };
    values.flat_map(|v| v.split(';')).filter_map(modern).max()
}
