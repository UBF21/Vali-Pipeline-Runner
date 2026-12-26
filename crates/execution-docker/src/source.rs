//! El commit viaja como `git bundle` a un volumen; la carpeta de trabajo nunca se monta (ADR 0003).

use std::path::Path;
use std::process::{Command, Stdio};

use vali_core::ports::EngineError;

use crate::process::{self, Watch, command, output, spawn};
use crate::resources::{RunResources, docker};

const LOAD: &str = "cat > /tmp/bundle && git init -q --bare /source/repo.git \
    && git -C /source/repo.git fetch -q /tmp/bundle \"$2:refs/heads/vali\" \
    && { [ \"$(git -C /source/repo.git rev-parse vali)\" = \"$1\" ] || { echo 'el commit cambió durante la copia'; exit 1; }; }";

pub struct Source {
    pub sha: String,
    pub volume: String,
    /// Identifica el repo para su caché: el remoto o, si no hay, la ruta.
    pub repo_key: String,
    /// Avisos sobre lo que la corrida no va a probar.
    pub warnings: Vec<String>,
}

pub fn load(
    repo: &Path,
    dirty: bool,
    image: &str,
    resources: &RunResources,
    watch: Watch,
) -> Result<Source, EngineError> {
    let head = output(git(repo, &["rev-parse", "--verify", "HEAD"]))
        .map_err(|e| EngineError::Environment(format!("no hay un commit que probar en {}: {e}", repo.display())))?;
    let root = output(git(repo, &["rev-parse", "--show-toplevel"]))?;
    let repo_key = output(git(repo, &["remote", "get-url", "origin"])).unwrap_or_else(|_| root.clone());

    let snapshot = if dirty { Some(Snapshot::take(repo, resources)?) } else { None };
    let (sha, reference) = match &snapshot {
        Some(snapshot) => (snapshot.sha.clone(), snapshot.reference.as_str()),
        None => (head, "HEAD"),
    };

    let volume = resources.name("run", "source");
    resources.create_volume(&volume)?;
    transfer(repo, image, resources, (&volume, &sha, reference), watch)?;
    Ok(Source { sha, volume, repo_key, warnings: warnings(repo, Path::new(&root), dirty)? })
}

/// Un commit suelto con la carpeta tal como está. La referencia se borra al soltarlo.
struct Snapshot<'a> {
    repo: &'a Path,
    sha: String,
    reference: String,
}

impl<'a> Snapshot<'a> {
    fn take(repo: &'a Path, resources: &RunResources) -> Result<Self, EngineError> {
        // Índice aparte: el del usuario no se toca
        let index = tempfile::NamedTempFile::new()
            .map_err(|e| EngineError::Environment(format!("no se pudo crear un índice temporal: {e}")))?
            .into_temp_path();
        let on_index = |args: &[&str]| {
            let mut command = git(repo, args);
            command.env("GIT_INDEX_FILE", &index);
            output(command)
        };
        on_index(&["read-tree", "HEAD"])?;
        // Los secretos locales no viajan aunque alguien olvidara ignorarlos
        on_index(&["add", "-A", "--", ":/", ":(top,exclude,glob)**/.vali-pipeline/secrets.*"])?;
        let tree = on_index(&["write-tree"])?;
        let identity = ["-c", "user.name=vali-pipeline", "-c", "user.email=vali-pipeline@localhost"];
        let commit = ["commit-tree", &tree, "-p", "HEAD", "-m", "cambios sin commit"];
        let sha = output(git(repo, &[&identity[..], &commit].concat()))?;
        let reference = format!("refs/vali/{}", resources.name("run", "snapshot"));
        output(git(repo, &["update-ref", &reference, &sha]))?;
        Ok(Self { repo, sha, reference })
    }
}

impl Drop for Snapshot<'_> {
    fn drop(&mut self) {
        // Si no se puede borrar solo queda una referencia suelta, que no afecta al repo
        let _ = output(git(self.repo, &["update-ref", "-d", &self.reference]));
    }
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
    target: (&str, &str, &str),
    watch: Watch,
) -> Result<(), EngineError> {
    let (volume, sha, reference) = target;
    let mut bundle =
        spawn(git(repo, &["bundle", "create", "-q", "-", reference]).stdout(Stdio::piped()).stderr(Stdio::null()))?;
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
        reference,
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

fn warnings(repo: &Path, root: &Path, dirty: bool) -> Result<Vec<String>, EngineError> {
    let mut warnings = Vec::new();
    let changes = output(git(repo, &["status", "--porcelain"]))?.lines().count();
    if changes > 0 {
        let what = if dirty { "se incluyen en la prueba" } else { "se prueba el commit, no esos cambios" };
        warnings.push(format!("hay {changes} archivo(s) sin commit: {what}"));
    }
    if root.join(".gitmodules").exists() {
        warnings.push("el repo usa submódulos, que todavía no se copian".into());
    }
    Ok(warnings)
}
