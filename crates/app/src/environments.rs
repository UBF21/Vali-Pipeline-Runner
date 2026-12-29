//! Qué hay en cada ambiente y qué falta por llegar, según los despliegues del historial y git.

use std::path::Path;

use serde::Serialize;
use vali_core::history::{RunStore, RunSummary};
use vali_core::plan::compile_deploy;
use vali_core::spec::{Environment, Target};

use crate::commit::{self, Commit};
use crate::{history, load};

/// Cuanto guarda el historial: un despliegue viejo sigue siendo el que está puesto.
const ALL_RUNS: i64 = 100_000;
const PENDING_SHOWN: usize = 50;

#[derive(Debug, Serialize)]
pub struct EnvironmentView {
    pub name: String,
    pub branch: String,
    pub protected: bool,
    pub kind: &'static str,
    pub place: String,
    pub current: Option<Deployed>,
    /// A lo que volvería un rollback.
    pub previous: Option<Deployed>,
    /// Commits de la rama que todavía no llegaron, del más reciente al más antiguo.
    pub pending: Vec<Commit>,
    /// `false` si git no pudo comparar la rama con lo desplegado.
    pub compared: bool,
    /// Los stages que recorre un despliegue.
    pub steps: Vec<String>,
    /// Por qué no hay recorrido, cuando el spec no permite armarlo.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Deployed {
    pub commit: String,
    pub subject: String,
    pub author: String,
    /// Segundos desde 1970.
    pub at: i64,
}

/// Cada despliegue apila una versión y cada vuelta atrás quita la última. `runs` llega de la más reciente a la más antigua.
fn versions<'a>(runs: &'a [RunSummary], environment: &str) -> Vec<&'a RunSummary> {
    let deploy = format!("deploy {environment}");
    let rollback = format!("rollback {environment}");
    let mut stack = Vec::new();
    for run in runs.iter().rev().filter(|r| r.succeeded) {
        if run.event == deploy {
            stack.push(run);
        } else if run.event == rollback {
            stack.pop();
        }
    }
    stack
}

fn place(environment: &Environment) -> (&'static str, String) {
    use vali_core::spec::Identity;
    let place = match &environment.identity {
        Identity::Aws { region, .. } => region.clone(),
        Identity::Ssh { host, .. } => host.clone(),
        Identity::Azure { .. } => String::new(),
    };
    let kind = match environment.target {
        Target::AwsEcs { .. } => "AWS ECS",
        Target::SshCompose { .. } => "VPS",
        Target::AzureContainerApp { .. } => "Azure Container Apps",
    };
    (kind, place)
}

#[derive(Debug, Serialize)]
pub struct Reach {
    pub name: String,
    /// Lo que hay puesto en el ambiente incluye el commit.
    pub reached: bool,
}

pub fn reach(repo: &Path, commit: &str) -> Result<Vec<Reach>, String> {
    let view = |e: EnvironmentView| {
        let reached = e.current.as_ref().is_some_and(|c| commit::is_ancestor(repo, commit, &c.commit));
        Reach { name: e.name, reached }
    };
    Ok(environments(repo)?.into_iter().map(view).collect())
}

pub fn environments(repo: &Path) -> Result<Vec<EnvironmentView>, String> {
    let spec = load(repo)?;
    let runs = match history(repo)? {
        Some(mut store) => store.list(false, ALL_RUNS).map_err(|e| e.to_string())?,
        None => Vec::new(),
    };
    let deployed = |run: &&RunSummary| {
        let (subject, author) = commit::describe(repo, &run.commit);
        Deployed { commit: run.commit.chars().take(7).collect(), subject, author, at: run.started_at }
    };
    let view = |environment: &Environment| {
        let stack = versions(&runs, &environment.name);
        let current = stack.last().map(deployed);
        let between = current.as_ref().map(|c| commit::between(repo, &c.commit, &environment.branch, PENDING_SHOWN));
        let compared = !matches!(between, Some(None));
        let pending = between.flatten().unwrap_or_default();
        let (kind, place) = place(environment);
        let (steps, problem) = match compile_deploy(&spec, &environment.name) {
            Ok(plan) => (plan.stages.into_iter().map(|s| s.name).collect(), None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        EnvironmentView {
            name: environment.name.clone(),
            branch: environment.branch.clone(),
            protected: environment.protected,
            kind,
            place,
            previous: stack.iter().rev().nth(1).map(deployed),
            current,
            pending,
            compared,
            steps,
            problem,
        }
    };
    Ok(spec.environments.iter().map(view).collect())
}
