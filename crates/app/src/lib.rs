//! Los casos de uso que la GUI comparte con la CLI: leer el spec y el historial, y correr el pipeline.

mod commit;
mod environments;
mod session;

use std::path::{Path, PathBuf};

use serde::Serialize;
use vali_core::history::RunStore;
use vali_core::spec::{Access, Event, PipelineSpec};
use vali_core::validate::{Level, has_errors, validate};
use vali_history_sqlite::SqliteStore;

pub use commit::{Commit, FileChange, run_files};
pub use environments::{Deployed, EnvironmentView, Reach, environments, reach};
pub use session::{Canceller, Session, deploy_command, run_command};

const DIRECTORY: &str = ".vali-pipeline";
const LISTED_RUNS: i64 = 30;

#[derive(Debug, Serialize)]
pub struct Overview {
    pub name: String,
    pub valid: bool,
    pub findings: Vec<FindingView>,
    pub stages: Vec<StageView>,
}

#[derive(Debug, Serialize)]
pub struct FindingView {
    pub level: &'static str,
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageView {
    pub name: String,
    pub depends_on: Vec<String>,
    pub events: Vec<&'static str>,
    pub access: &'static str,
}

#[derive(Debug, Serialize)]
pub struct RunView {
    pub id: i32,
    /// Segundos desde 1970.
    pub started_at: i64,
    pub commit: String,
    pub event: String,
    pub result: &'static str,
    pub seconds: f64,
    pub subject: String,
    pub author: String,
}

#[derive(Debug, Serialize)]
pub struct StageLog {
    pub name: String,
    pub status: String,
    pub seconds: f64,
    pub log: String,
    /// Segundos desde que empezó la corrida.
    pub offset: Option<f64>,
    pub depends_on: Vec<String>,
}

fn load(repo: &Path) -> Result<PipelineSpec, String> {
    let path = repo.join(DIRECTORY).join("spec.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("no se pudo leer {}: {e}", path.display()))?;
    PipelineSpec::from_json(&text).map_err(|e| e.to_string())
}

/// El spec del repo, con lo que la validación encuentre.
pub fn overview(repo: &Path) -> Result<Overview, String> {
    let spec = load(repo)?;
    let findings = validate(&spec);
    let valid = !has_errors(&findings);
    let mut findings: Vec<FindingView> = findings
        .into_iter()
        .map(|f| {
            let level = if f.level == Level::Error { "error" } else { "warning" };
            FindingView { level, text: f.to_string() }
        })
        .collect();
    if commit::is_subfolder(repo) {
        let text = "Esta carpeta es una subcarpeta de un repo: se ejecutará el repo entero, no solo ella.";
        findings.push(FindingView { level: "warning", text: text.into() });
    }
    let stages = spec
        .stages
        .iter()
        .map(|stage| StageView {
            name: stage.name.clone(),
            depends_on: stage.depends_on.clone(),
            events: spec.events_of(stage).into_iter().map(event_name).collect(),
            access: match stage.access {
                Access::None => "none",
                Access::Plan => "plan",
                Access::Deploy => "deploy",
            },
        })
        .collect();
    Ok(Overview { name: spec.name, valid, findings, stages })
}

fn event_name(event: Event) -> &'static str {
    match event {
        Event::PullRequest => "pullRequest",
        Event::Push => "push",
        Event::Manual => "manual",
    }
}

/// El historial, si el repo ya tiene uno: mirar no crea archivos.
fn history(repo: &Path) -> Result<Option<SqliteStore>, String> {
    let path: PathBuf = repo.join(DIRECTORY).join("history.db");
    if !path.exists() {
        return Ok(None);
    }
    SqliteStore::open(&path).map(Some).map_err(|e| e.to_string())
}

pub fn runs(repo: &Path) -> Result<Vec<RunView>, String> {
    let Some(mut store) = history(repo)? else { return Ok(Vec::new()) };
    let listed = store.list(false, LISTED_RUNS).map_err(|e| e.to_string())?;
    let mut view = |run: vali_core::history::RunSummary| -> Result<RunView, String> {
        let seconds = duration(&store.stages(run.id).map_err(|e| e.to_string())?);
        let (subject, author) = commit::describe(repo, &run.commit);
        Ok(RunView {
            id: run.id,
            seconds,
            subject,
            author,
            started_at: run.started_at,
            commit: run.commit.chars().take(7).collect(),
            event: run.event,
            result: match (run.cancelled, run.succeeded) {
                (true, _) => "cancelada",
                (false, true) => "correcta",
                (false, false) => "falló",
            },
        })
    };
    listed.into_iter().map(&mut view).collect()
}

/// Hasta que terminó el último stage; las corridas sin ese dato suman sus stages.
fn duration(stages: &[vali_core::history::StageRecord]) -> f64 {
    let ends = stages.iter().filter_map(|s| s.offset_millis.map(|o| o + s.millis));
    let millis = ends.max().unwrap_or_else(|| stages.iter().map(|s| s.millis).sum());
    millis as f64 / 1000.0
}

pub fn run_log(repo: &Path, run_id: i32) -> Result<Vec<StageLog>, String> {
    let Some(mut store) = history(repo)? else { return Ok(Vec::new()) };
    let stages = store.stages(run_id).map_err(|e| e.to_string())?;
    let view = |s: vali_core::history::StageRecord| StageLog {
        name: s.name,
        status: s.status,
        seconds: s.millis as f64 / 1000.0,
        log: s.log,
        offset: s.offset_millis.map(|o| o as f64 / 1000.0),
        depends_on: s.depends_on,
    };
    Ok(stages.into_iter().map(view).collect())
}
