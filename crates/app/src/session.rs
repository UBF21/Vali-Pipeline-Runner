//! Una corrida de la CLI como proceso hijo: su salida línea a línea y cómo cancelarla.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

pub struct Session {
    child: Child,
    readers: Vec<JoinHandle<()>>,
    input: Canceller,
}

/// Cerrar la entrada es la señal de cancelar; también ocurre sola si la aplicación muere.
#[derive(Clone)]
pub struct Canceller(Arc<Mutex<Option<ChildStdin>>>);

impl Canceller {
    pub fn cancel(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
}

/// `vali-pipeline run` sobre ese repo, contado como eventos para dibujarlo en vivo.
pub fn run_command(cli: &Path, repo: &Path, event: &str) -> Result<Command, String> {
    let event = match event {
        "pullRequest" => "pull-request",
        "push" => "push",
        "manual" => "manual",
        other => return Err(format!("evento desconocido: {other}")),
    };
    let mut command = pipeline(cli, "run", repo);
    command.args(["--event", event]);
    Ok(command)
}

/// `vali-pipeline deploy` o `rollback`. Las guardas las aplica la CLI; aquí solo no se deja colar otra cosa.
pub fn deploy_command(
    cli: &Path,
    repo: &Path,
    action: &str,
    environment: &str,
    confirm: Option<&str>,
) -> Result<Command, String> {
    if action != "deploy" && action != "rollback" {
        return Err(format!("acción desconocida: {action}"));
    }
    if !crate::load(repo)?.environments.iter().any(|e| e.name == environment) || environment.starts_with('-') {
        return Err(format!("el spec no declara el ambiente {environment}"));
    }
    let mut command = pipeline(cli, action, repo);
    command.args(["--environment", environment]);
    if let Some(confirm) = confirm {
        command.args(["--confirm", confirm]);
    }
    Ok(command)
}

/// La CLI contando eventos y cancelable al cerrar su entrada.
fn pipeline(cli: &Path, subcommand: &str, repo: &Path) -> Command {
    let mut command = Command::new(cli);
    command.arg(subcommand).arg("--repo").arg(repo).args(["--events", "--cancel-on-stdin"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Sin ventana de consola detrás de la aplicación
        command.creation_flags(0x0800_0000);
    }
    command
}

impl Session {
    pub fn start(mut command: Command, on_line: impl Fn(String) + Send + Sync + 'static) -> Result<Self, String> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| format!("no se pudo ejecutar vali-pipeline: {e}"))?;
        let on_line = Arc::new(on_line);
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            readers.push(forward(out, on_line.clone()));
        }
        if let Some(errors) = child.stderr.take() {
            readers.push(forward(errors, on_line));
        }
        let input = Canceller(Arc::new(Mutex::new(child.stdin.take())));
        Ok(Self { child, readers, input })
    }

    pub fn canceller(&self) -> Canceller {
        self.input.clone()
    }

    /// Espera al final. `None` si el proceso murió sin código.
    pub fn wait(mut self) -> Option<i32> {
        // La entrada sigue abierta: `Child::wait` la cerraría y eso cancela
        let code = self.child.wait().ok().and_then(|status| status.code());
        for reader in self.readers {
            // Un lector que entró en pánico solo pierde líneas
            let _ = reader.join();
        }
        code
    }
}

fn forward(
    source: impl Read + Send + 'static,
    on_line: Arc<impl Fn(String) + Send + Sync + 'static>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(source);
        let mut line = Vec::new();
        // Por bytes: la salida de una herramienta no tiene por qué ser UTF-8
        while reader.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
            on_line(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_owned());
            line.clear();
        }
    })
}
