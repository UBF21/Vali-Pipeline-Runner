//! El commit viaja como `git bundle` a un volumen; la carpeta de trabajo nunca se monta (ADR 0003).

use std::path::Path;
use std::process::{Command, Stdio};

use vali_core::ports::EngineError;

use crate::process::{self, Watch, command, output, spawn};
use crate::resources::{RunResources, docker};

const LOAD: &str = "cat > /tmp/bundle && git init -q --bare /source/repo.git \
    && git -C /source/repo.git fetch -q /tmp/bundle HEAD:refs/heads/vali \
    && { [ \"$(git -C /source/repo.git rev-parse vali)\" = \"$1\" ] || { echo 'el commit cambió durante la copia'; exit 1; }; }";

pub struct Source {
    pub sha: String,
    pub volume: String,
    /// Identifica el repo para su caché: el remoto o, si no hay, la ruta.
    pub repo_key: String,
    /// Avisos sobre lo que la corrida no va a probar.
    pub warnings: Vec<String>,
}

pub fn load(repo: &Path, image: &str, resources: &RunResources, watch: Watch) -> Result<Source, EngineError> {
    let sha = output(git(repo, &["rev-parse", "--verify", "HEAD"]))
        .map_err(|e| EngineError::Environment(format!("no hay un commit que probar en {}: {e}", repo.display())))?;
    let root = output(git(repo, &["rev-parse", "--show-toplevel"]))?;
    let repo_key = output(git(repo, &["remote", "get-url", "origin"])).unwrap_or_else(|_| root.clone());

    let volume = resources.name("run", "source");
    resources.create_volume(&volume)?;
    transfer(repo, image, resources, (&volume, &sha), watch)?;
    Ok(Source { sha, volume, repo_key, warnings: warnings(repo, Path::new(&root))? })
}

fn git(repo: &Path, args: &[&str]) -> Command {
    let mut git = command("git");
    git.arg("-C").arg(repo).args(args);
    git
}

fn transfer(
    repo: &Path,
    image: &str,
    resources: &RunResources,
    target: (&str, &str),
    watch: Watch,
) -> Result<(), EngineError> {
    let mut bundle =
        spawn(git(repo, &["bundle", "create", "-q", "-", "HEAD"]).stdout(Stdio::piped()).stderr(Stdio::null()))?;
    let (volume, sha) = target;
    let mount = format!("{volume}:/source");
    let mut receive = docker(&[
        "run",
        "--rm",
        "-i",
        "--label",
        &resources.label(),
        "-v",
        &mount,
        image,
        "sh",
        "-ec",
        LOAD,
        "sh",
        sha,
    ]);
    if let Some(stdout) = bundle.stdout.take() {
        receive.stdin(Stdio::from(stdout));
    }
    let received = process::checked("la copia del commit", receive, watch);
    // El Command ya soltó el pipe: si el receptor murió antes, git termina con error en lugar de quedarse esperando
    let bundled = bundle.wait().is_ok_and(|status| status.success());
    received?;
    if bundled { Ok(()) } else { Err(EngineError::Environment("`git bundle` falló: ¿es un clon parcial?".into())) }
}

fn warnings(repo: &Path, root: &Path) -> Result<Vec<String>, EngineError> {
    let mut warnings = Vec::new();
    let changes = output(git(repo, &["status", "--porcelain"]))?.lines().count();
    if changes > 0 {
        warnings.push(format!("hay {changes} archivo(s) sin commit: se prueba el commit, no esos cambios"));
    }
    if root.join(".gitmodules").exists() {
        warnings.push("el repo usa submódulos, que todavía no se copian".into());
    }
    Ok(warnings)
}
