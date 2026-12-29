//! La ventana: traduce órdenes de la interfaz a los casos de uso de `vali-app`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use vali_app::{
    Canceller, EnvironmentView, FileChange, Overview, Reach, RunView, Session, StageLog, deploy_command, run_command,
};

/// Una sola corrida a la vez; aquí queda cómo cancelarla.
#[derive(Default)]
struct Running(Mutex<Option<Canceller>>);

impl Running {
    fn slot(&self) -> MutexGuard<'_, Option<Canceller>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum RunMessage {
    Line { text: String },
    Finished { code: Option<i32> },
}

/// La carpeta dada al abrir la aplicación.
#[tauri::command]
fn initial_repo() -> Option<String> {
    std::env::args().nth(1)
}

#[tauri::command(async)]
fn pick_repo(app: AppHandle) -> Option<String> {
    let folder = app.dialog().file().blocking_pick_folder()?.into_path().ok()?;
    Some(folder.to_string_lossy().into_owned())
}

#[tauri::command(async)]
fn open_repo(path: String) -> Result<Overview, String> {
    vali_app::overview(Path::new(&path))
}

#[tauri::command(async)]
fn list_runs(path: String) -> Result<Vec<RunView>, String> {
    vali_app::runs(Path::new(&path))
}

#[tauri::command(async)]
fn run_log(path: String, run: i32) -> Result<Vec<StageLog>, String> {
    vali_app::run_log(Path::new(&path), run)
}

#[tauri::command(async)]
fn list_environments(path: String) -> Result<Vec<EnvironmentView>, String> {
    vali_app::environments(Path::new(&path))
}

#[tauri::command(async)]
fn run_reach(path: String, commit: String) -> Result<Vec<Reach>, String> {
    vali_app::reach(Path::new(&path), &commit)
}

#[tauri::command(async)]
fn run_files(path: String, commit: String) -> Vec<FileChange> {
    vali_app::run_files(Path::new(&path), &commit)
}

/// La CLI que acompaña a la aplicación; `VALI_PIPELINE_BIN` permite usar otra.
fn cli_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("VALI_PIPELINE_BIN") {
        return Ok(path.into());
    }
    let name = format!("vali-pipeline{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(name);
    if beside.is_file() {
        return Ok(beside);
    }
    Err(format!("no está {}: compílalo junto a la aplicación", beside.display()))
}

#[tauri::command(async)]
fn start_run(
    app: AppHandle,
    running: State<'_, Running>,
    path: String,
    event: String,
    on_message: Channel<RunMessage>,
) -> Result<(), String> {
    let command = run_command(&cli_path()?, Path::new(&path), &event)?;
    launch(app, &running, command, on_message)
}

#[tauri::command(async)]
fn start_deploy(
    app: AppHandle,
    running: State<'_, Running>,
    path: String,
    action: String,
    environment: String,
    confirm: Option<String>,
    on_message: Channel<RunMessage>,
) -> Result<(), String> {
    let command = deploy_command(&cli_path()?, Path::new(&path), &action, &environment, confirm.as_deref())?;
    launch(app, &running, command, on_message)
}

fn launch(
    app: AppHandle,
    running: &Running,
    command: std::process::Command,
    on_message: Channel<RunMessage>,
) -> Result<(), String> {
    let mut slot = running.slot();
    if slot.is_some() {
        return Err("ya hay una corrida en curso".into());
    }
    let lines = on_message.clone();
    // Si la ventana ya no escucha, la corrida sigue y queda en el historial
    let session = Session::start(command, move |text| drop(lines.send(RunMessage::Line { text })))?;
    *slot = Some(session.canceller());
    std::thread::spawn(move || {
        let code = session.wait();
        app.state::<Running>().slot().take();
        drop(on_message.send(RunMessage::Finished { code }));
    });
    Ok(())
}

#[tauri::command]
fn cancel_run(running: State<'_, Running>) {
    if let Some(canceller) = running.slot().as_ref() {
        canceller.cancel();
    }
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Running::default())
        .invoke_handler(tauri::generate_handler![
            initial_repo,
            pick_repo,
            open_repo,
            list_runs,
            run_log,
            run_files,
            run_reach,
            list_environments,
            start_run,
            start_deploy,
            cancel_run
        ])
        .run(tauri::generate_context!());
    if let Err(e) = app {
        eprintln!("no se pudo abrir la aplicación: {e}");
        std::process::exit(1);
    }
}
