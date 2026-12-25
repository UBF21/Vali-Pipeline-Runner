//! Sobre repos git temporales.

use std::process::Command;

use tempfile::TempDir;

use super::*;

fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    for args in [&["init", "-q", "-b", "trabajo"][..], &["add", "."]] {
        assert!(Command::new("git").arg("-C").arg(dir.path()).args(args).status().unwrap().success());
    }
    dir
}

fn facts(files: &[(&str, &str)]) -> RepoFacts {
    detect(repo(files).path()).unwrap()
}

const PROJECT: &str = "<Project><PropertyGroup><TargetFramework>net8.0</TargetFramework></PropertyGroup></Project>";
const TESTS: &str =
    r#"<Project><ItemGroup><PackageReference Include="Microsoft.NET.Test.Sdk" /></ItemGroup></Project>"#;

#[test]
fn files_with_non_ascii_names_are_seen() {
    let found = facts(&[("Gestión/Gestión.csproj", PROJECT), ("á.sh", "true")]);
    assert_eq!(found.dotnet.unwrap().solution.as_deref(), Some("Gestión/Gestión.csproj"));
    assert!(found.shell_scripts);
}

#[test]
fn the_highest_modern_framework_wins_and_global_json_is_exact() {
    let library = PROJECT.replace("net8.0", "netstandard2.0");
    let multi = PROJECT.replace(
        "<TargetFramework>net8.0</TargetFramework>",
        "<TargetFrameworks>net48;net8.0;net9.0</TargetFrameworks>",
    );
    let version = |files: &[(&str, &str)]| facts(files).dotnet.unwrap().version;
    assert_eq!(version(&[("A.sln", ""), ("a/a.csproj", &library), ("b/b.csproj", &multi)]), "9");
    assert_eq!(version(&[("a.csproj", PROJECT), ("global.json", r#"{"sdk":{"version":"8.0.100"}}"#)]), "8.0.100");
    assert_eq!(version(&[("A.slnx", ""), ("a/a.csproj", PROJECT)]), "10", ".slnx necesita un SDK nuevo");
}

#[test]
fn a_dotnet_target_is_found_or_declared_ambiguous() {
    let nested = facts(&[("src/App.sln", r"A\A.csproj"), ("src/A/A.csproj", PROJECT)]).dotnet.unwrap();
    assert_eq!(nested.solution.as_deref(), Some("src/App.sln"));
    assert!(!nested.ambiguous);
    assert!(facts(&[("a/a.csproj", PROJECT), ("b/b.csproj", PROJECT)]).dotnet.unwrap().ambiguous);
}

#[test]
fn tests_outside_the_solution_do_not_count() {
    let outside = facts(&[("App.sln", "src\\A.csproj"), ("src/A.csproj", PROJECT), ("t/T.csproj", TESTS)]);
    let dotnet = outside.dotnet.unwrap();
    assert!(!dotnet.has_tests && dotnet.tests_outside);
    let inside = facts(&[("App.sln", "t\\T.csproj"), ("t/T.csproj", TESTS)]).dotnet.unwrap();
    assert!(inside.has_tests && !inside.tests_outside);
}

#[test]
fn node_versions_and_managers_come_from_what_matches() {
    let node = |package: &str, lock: &str| facts(&[("package.json", package), (lock, "{}")]).node.unwrap();
    for (range, expected) in
        [(">=0.10.0", "24"), (">=18", "24"), ("^18 || >=22", "24"), ("18.x", "18"), (">=18 <21", "18")]
    {
        let package = format!(r#"{{"engines":{{"node":"{range}"}}}}"#);
        assert_eq!(node(&package, "package-lock.json").node_version, expected, "{range}");
    }
    assert_eq!(node(r#"{"packageManager":"npm@10.2.0"}"#, "bun.lock").manager_version, None);
    assert_eq!(node(r#"{"packageManager":"pnpm@9.1.0"}"#, "pnpm-lock.yaml").manager_version.as_deref(), Some("9.1.0"));
}

#[test]
fn dependencies_are_audited_only_when_there_is_something_readable() {
    let audit = |package: &str, lock: &str| facts(&[("package.json", package), (lock, "{}")]).node.unwrap().auditable;
    let with = r#"{"dependencies":{"a":"1"}}"#;
    assert!(audit(with, "package-lock.json"));
    assert!(!audit(with, "bun.lockb"));
    assert!(!audit("{}", "package-lock.json"));
}

#[test]
fn a_solution_style_tsconfig_is_noticed() {
    let package = r#"{"devDependencies":{"typescript":"5"}}"#;
    let node = facts(&[("package.json", package), ("tsconfig.json", r#"{"files":[],"references":[]}"#)]).node.unwrap();
    assert!(node.has_tsconfig && node.tsconfig_references);
}

#[test]
fn reusable_terraform_modules_are_not_validated_alone() {
    let found = facts(&[("env/main.tf", ""), ("lib/net/main.tf", "configuration_aliases = [aws.b]")]);
    assert_eq!(found.terraform_dirs, ["env"]);
}

#[test]
fn a_subfolder_is_refused_and_main_beats_the_current_branch() {
    let dir = repo(&[("sub/a.txt", "x")]);
    assert!(detect(&dir.path().join("sub")).is_err());
    let git = |args: &[&str]| {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@t"];
        assert!(Command::new("git").arg("-C").arg(dir.path()).args(identity).args(args).status().unwrap().success());
    };
    git(&["commit", "-qm", "a"]);
    assert_eq!(detect(dir.path()).unwrap().branch, "trabajo");
    git(&["branch", "main"]);
    assert_eq!(detect(dir.path()).unwrap().branch, "main");
}
