//! `history` y `logs`, y el registro de cada corrida. El historial nunca cambia el resultado.

use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use vali_core::history::{RunRecord, RunStore, StageRecord};
use vali_core::plan::ExecutionPlan;
use vali_core::ports::{RunEvent, RunReport, StageStatus};
use vali_history_sqlite::SqliteStore;

use crate::Exit;
use crate::reporter::label;

const DIRECTORY: &str = ".vali-pipeline";
const KEPT_LINES: usize = 2000;

fn database(repo: &Path) -> PathBuf {
    repo.join(DIRECTORY).join("history.db")
}

/// Junta la salida de cada stage mientras corre.
pub struct Recorder {
    started_at: i64,
    logs: Mutex<HashMap<String, VecDeque<String>>>,
    clock: Instant,
    offsets: Mutex<HashMap<String, i64>>,
}

impl Recorder {
    pub fn start() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let started_at = i64::try_from(now).unwrap_or_default();
        Self { started_at, logs: Mutex::default(), clock: Instant::now(), offsets: Mutex::default() }
    }

    pub fn observe(&self, event: &RunEvent) {
        if let RunEvent::StageStarted { stage } = event {
            let offset = i64::try_from(self.clock.elapsed().as_millis()).unwrap_or(i64::MAX);
            self.offsets.lock().unwrap_or_else(PoisonError::into_inner).insert(stage.clone(), offset);
        }
        let (stage, line) = match event {
            RunEvent::Output { stage, line } => (stage, line.clone()),
            RunEvent::StepStarted { stage, step } => (stage, format!("── {step}")),
            RunEvent::StageProblem { stage, message } => (stage, format!("✗ {message}")),
            _ => return,
        };
        let mut logs = self.logs.lock().unwrap_or_else(PoisonError::into_inner);
        let lines = logs.entry(stage.clone()).or_default();
        lines.push_back(line);
        if lines.len() > KEPT_LINES {
            lines.pop_front();
        }
    }

    /// Solo en repos que usan la herramienta: no crea carpetas en repos ajenos.
    /// Un fallo al guardar se avisa: en un despliegue, la versión puesta queda sin registrar.
    pub fn save(
        self,
        plan: &ExecutionPlan,
        repo: &Path,
        commit: String,
        event: &str,
        report: &RunReport,
    ) -> Option<i32> {
        if !repo.join(DIRECTORY).is_dir() {
            return None;
        }
        let mut logs = self.logs.into_inner().unwrap_or_else(PoisonError::into_inner);
        let offsets = self.offsets.into_inner().unwrap_or_else(PoisonError::into_inner);
        let depends_on = |name: &str| plan.stages.iter().find(|p| p.name == name).map(|p| p.depends_on.clone());
        let stage = |s: &vali_core::ports::StageReport| StageRecord {
            offset_millis: offsets.get(&s.name).copied(),
            depends_on: depends_on(&s.name).unwrap_or_default(),
            name: s.name.clone(),
            status: label(s.status).to_owned(),
            millis: i64::try_from(s.elapsed.as_millis()).unwrap_or(i64::MAX),
            log: logs.remove(&s.name).map(|l| Vec::from(l).join("\n")).unwrap_or_default(),
        };
        let record = RunRecord {
            started_at: self.started_at,
            commit,
            event: event.to_owned(),
            succeeded: report.succeeded(),
            cancelled: report.stages.iter().any(|s| s.status == StageStatus::Cancelled),
            stages: report.stages.iter().map(stage).collect(),
        };
        keep_out_of_git(repo);
        SqliteStore::open(&database(repo))
            .and_then(|mut store| store.save(&record))
            .map_err(|e| println!("! no se guardó el {e}"))
            .ok()
    }
}

/// El historial no debe acabar en un commit aunque el repo no lo ignore todavía.
fn keep_out_of_git(repo: &Path) {
    let ignored = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["check-ignore", "-q", ".vali-pipeline/history.db"])
        // Heredar la entrada dejaba a git colgado mientras `--cancel-on-stdin` la lee (Windows)
        .stdin(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let file = repo.join(DIRECTORY).join(".gitignore");
    if ignored || file.exists() {
        return;
    }
    if let Err(e) = std::fs::write(
        &file,
        "history.db*
*.local.env
.gitignore
",
    ) {
        println!("! añade .vali-pipeline/history.db a .gitignore: {e}");
    }
}

fn open(repo: &Path) -> Result<Option<SqliteStore>, Exit> {
    let path = database(repo);
    if !path.exists() {
        println!("Todavía no hay historial.");
        return Ok(None);
    }
    SqliteStore::open(&path).map(Some).map_err(|e| broken(&e))
}

fn broken(error: &dyn std::fmt::Display) -> Exit {
    eprintln!("{error}");
    Exit::NotReady
}

pub fn list(repo: &Path, only_failed: bool, limit: i64) -> Result<Exit, Exit> {
    let Some(mut store) = open(repo)? else { return Ok(Exit::Success) };
    let now = Recorder::start().started_at;
    for run in store.list(only_failed, limit).map_err(|e| broken(&e))? {
        let result = match (run.cancelled, run.succeeded) {
            (true, _) => "cancelada",
            (false, true) => "correcta",
            (false, false) => "falló",
        };
        let ago = age(now - run.started_at);
        println!("#{:<4} {result:<9} {:.7}  {:<11} {ago}", run.id, run.commit, run.event);
    }
    Ok(Exit::Success)
}

fn age(seconds: i64) -> String {
    match seconds.max(0) {
        s if s < 60 => "hace un momento".into(),
        s if s < 3600 => format!("hace {} min", s / 60),
        s if s < 86_400 => format!("hace {} h", s / 3600),
        s => format!("hace {} días", s / 86_400),
    }
}

pub fn logs(repo: &Path, run_id: i32, only_stage: Option<&str>) -> Result<Exit, Exit> {
    let Some(mut store) = open(repo)? else { return Ok(Exit::Success) };
    let stages = store.stages(run_id).map_err(|e| broken(&e))?;
    let chosen: Vec<&StageRecord> = stages.iter().filter(|s| only_stage.is_none_or(|name| s.name == name)).collect();
    if chosen.is_empty() {
        eprintln!("No hay nada con ese número de corrida o nombre de stage.");
        return Ok(Exit::InvalidSpec);
    }
    for stage in chosen {
        println!("== {}: {} ({:.1} s)", stage.name, stage.status, stage.millis as f64 / 1000.0);
        println!("{}", stage.log);
    }
    Ok(Exit::Success)
}
