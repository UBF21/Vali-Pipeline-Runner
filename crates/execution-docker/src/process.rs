//! Procesos hijos con salida en vivo, plazo y cancelación.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use vali_core::ports::EngineError;

const POLL: Duration = Duration::from_millis(50);
const SHORT_COMMAND_LIMIT: Duration = Duration::from_secs(120);
const TAIL_LINES: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// `None` si lo terminó una señal.
    Exited(Option<i32>),
    TimedOut,
    Cancelled,
}

/// Cuándo dejar de esperar.
#[derive(Clone, Copy)]
pub struct Watch<'a> {
    pub cancel: &'a AtomicBool,
    pub deadline: Option<Instant>,
}

impl Watch<'_> {
    pub fn interruption(&self) -> Option<Outcome> {
        if self.cancel.load(Ordering::SeqCst) {
            return Some(Outcome::Cancelled);
        }
        self.deadline.is_some_and(|d| Instant::now() >= d).then_some(Outcome::TimedOut)
    }
}

pub fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    detach_from_ctrl_c(&mut command);
    command
}

/// Ctrl+C lo gestiona la CLI: si llegara también a los hijos, mataría la limpieza a medias.
#[cfg(windows)]
fn detach_from_ctrl_c(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(CREATE_NEW_PROCESS_GROUP);
}

#[cfg(unix)]
fn detach_from_ctrl_c(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

pub fn spawn(command: &mut Command) -> Result<Child, EngineError> {
    let program = command.get_program().to_string_lossy().into_owned();
    command.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => EngineError::Environment(format!("no se encontró `{program}` en el PATH")),
        _ => EngineError::Environment(format!("no se pudo ejecutar `{program}`: {e}")),
    })
}

/// Ejecuta entregando cada línea (stdout y stderr) en cuanto llega.
pub fn stream(mut command: Command, watch: Watch, on_line: &(dyn Fn(String) + Sync)) -> Result<Outcome, EngineError> {
    let mut child = spawn(command.stdout(Stdio::piped()).stderr(Stdio::piped()))?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    std::thread::scope(|scope| {
        scope.spawn(move || read_lines(stdout, on_line));
        scope.spawn(move || read_lines(stderr, on_line));
        wait(&mut child, watch)
    })
}

fn wait(child: &mut Child, watch: Watch) -> Result<Outcome, EngineError> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(Outcome::Exited(status.code())),
            Ok(None) => {}
            Err(e) => return Err(EngineError::Environment(format!("se perdió el control de un proceso: {e}"))),
        }
        if let Some(interruption) = watch.interruption() {
            // Si ya terminó, kill falla y no importa
            kill_tree(child);
            let _ = child.wait();
            return Ok(interruption);
        }
        std::thread::sleep(POLL);
    }
}

/// Matar solo `docker` dejaría vivo a `docker-buildx`, que mantiene abiertos los pipes de salida.
fn kill_tree(child: &mut Child) {
    let id = child.id();
    let mut killer = if cfg!(windows) { command("taskkill") } else { command("kill") };
    if cfg!(windows) {
        killer.args(["/T", "/F", "/PID", &id.to_string()]);
    } else {
        killer.args(["-KILL", "--", &format!("-{id}")]);
    }
    // Si falla, queda el `kill` directo de abajo
    let _ = killer.stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
}

fn read_lines(pipe: Option<impl Read>, on_line: &(dyn Fn(String) + Sync)) {
    let Some(pipe) = pipe else { return };
    let mut reader = BufReader::new(pipe);
    let mut buffer = Vec::new();
    // Por bytes: la salida de un build no siempre es UTF-8 válido
    while reader.read_until(b'\n', &mut buffer).is_ok_and(|n| n > 0) {
        on_line(String::from_utf8_lossy(&buffer).trim_end_matches(['\r', '\n']).to_owned());
        buffer.clear();
    }
}

/// Ejecuta en silencio. Si falla, el error incluye las últimas líneas de la salida.
pub fn checked(what: &str, command: Command, watch: Watch) -> Result<(), EngineError> {
    let lines = Mutex::new(VecDeque::new());
    let collect = |line: String| {
        if let Ok(mut lines) = lines.lock() {
            lines.push_back(line);
            if lines.len() > TAIL_LINES {
                lines.pop_front();
            }
        }
    };
    match stream(command, watch, &collect)? {
        Outcome::Exited(Some(0)) => Ok(()),
        Outcome::Exited(_) => {
            let tail = Vec::from(lines.into_inner().unwrap_or_default()).join("\n");
            Err(EngineError::Environment(format!("{what} falló:\n{tail}")))
        }
        Outcome::TimedOut => Err(EngineError::Environment(format!("{what}: se agotó el tiempo"))),
        Outcome::Cancelled => Err(EngineError::Cancelled),
    }
}

/// Salida estándar de un comando corto.
pub fn output(mut command: Command) -> Result<String, EngineError> {
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = spawn(command.stdout(Stdio::piped()).stderr(Stdio::piped()))?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let (sender, receiver) = mpsc::channel();
    // Los lectores van aparte para poder abandonar un daemon colgado
    std::thread::spawn(move || {
        let read = |pipe: Option<Box<dyn Read + Send>>| {
            let mut bytes = Vec::new();
            pipe.map(|mut p| p.read_to_end(&mut bytes));
            bytes
        };
        let errors = std::thread::spawn(move || stderr.map(|p| Box::new(p) as Box<dyn Read + Send>)).join();
        let _ =
            sender.send((read(stdout.map(|p| Box::new(p) as Box<dyn Read + Send>)), read(errors.unwrap_or_default())));
    });
    let Ok((stdout, stderr)) = receiver.recv_timeout(SHORT_COMMAND_LIMIT) else {
        kill_tree(&mut child);
        return Err(EngineError::Environment(format!("`{program}` no respondió a tiempo")));
    };
    let status = child.wait().map_err(|e| EngineError::Environment(format!("`{program}`: {e}")))?;
    let result = std::process::Output { status, stdout, stderr };
    if result.status.success() {
        return Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned());
    }
    Err(EngineError::Environment(format!("`{program}`: {}", String::from_utf8_lossy(&result.stderr).trim())))
}
