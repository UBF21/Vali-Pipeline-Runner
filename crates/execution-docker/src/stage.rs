//! Ciclo de vida de un stage: código limpio, servicios, herramientas, artefactos y pasos.

use std::collections::BTreeMap;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use vali_core::plan::{PlannedService, PlannedStage, PlannedStep};
use vali_core::ports::{EngineError, EventSink, RunEvent, Sensitive, StageStatus};
use vali_core::spec::{Access, Artifact, Event, History, Mode};

use crate::daemon::{self, ImageCache};
use crate::process::{Outcome, Watch, checked, output, stream};
use crate::resources::{RunResources, cache_name, create_cache, docker};
use crate::source::Source;

fn is_running(container: &str) -> bool {
    output(docker(&["inspect", "--format", "{{.State.Running}}", container])).is_ok_and(|state| state == "true")
}

/// 125-127 son de Docker o del shell y desde 128, señales: la comprobación no llegó a hacerse.
fn never_checked(code: Option<i32>, container_alive: bool) -> Result<(), EngineError> {
    match code {
        Some(code) if code < 125 && container_alive => Ok(()),
        _ => {
            let code = code.map_or_else(|| "una señal".into(), |c| format!("el código {c}"));
            let message = format!("el paso terminó con {code}: no llegó a comprobar nada");
            Err(EngineError::Environment(message))
        }
    }
}

const KEEP_ALIVE: &str = "while :; do sleep 3600; done";
const SERVICE_READY_LIMIT: Duration = Duration::from_secs(120);

pub struct StageRunner<'a> {
    pub event: Event,
    pub resources: &'a RunResources,
    pub source: &'a Source,
    pub base_image: &'a str,
    pub cancel: &'a AtomicBool,
    pub sensitive: &'a Sensitive,
    /// Lo que los scripts saben del ambiente, al desplegar.
    pub variables: Option<&'a BTreeMap<String, String>>,
    pub on_event: &'a EventSink<'a>,
}

enum Stop {
    /// Un paso falló: es el resultado de la comprobación.
    StepFailed,
    /// El stage no pudo hacer su trabajo.
    Problem(EngineError),
    Interrupted(Outcome),
}

/// Cachés propias del stage; el candado de imágenes vive mientras viva esto.
struct Caches {
    tools: Option<String>,
    images: Option<ImageCache>,
}

impl From<EngineError> for Stop {
    fn from(error: EngineError) -> Self {
        Self::Problem(error)
    }
}

impl StageRunner<'_> {
    pub fn run(&self, stage: &PlannedStage) -> StageStatus {
        let start = Instant::now();
        (self.on_event)(RunEvent::StageStarted { stage: stage.name.clone() });
        let watch = Watch { cancel: self.cancel, deadline: Some(start + stage.timeout) };
        let (caches, result) = match self.caches(stage) {
            Ok(caches) => {
                let result = self.execute(stage, &caches, watch);
                (Some(caches), result)
            }
            Err(e) => (None, Err(Stop::from(e))),
        };
        let status = self.status(stage, result, watch);
        if let Err(e) = self.resources.release_stage(&stage.name) {
            (self.on_event)(RunEvent::Warning(format!("'{}' no liberó sus recursos: {e}", stage.name)));
        }
        // Se sueltan después de borrar el daemon que usaba el volumen
        drop(caches);
        (self.on_event)(RunEvent::StageFinished { stage: stage.name.clone(), status, elapsed: start.elapsed() });
        status
    }

    fn status(&self, stage: &PlannedStage, result: Result<(), Stop>, watch: Watch) -> StageStatus {
        let problem = match result {
            Ok(()) => return StageStatus::Passed,
            Err(Stop::StepFailed) if stage.mode == Mode::Report => return StageStatus::Reported,
            Err(Stop::StepFailed) => return StageStatus::Failed,
            Err(Stop::Interrupted(outcome)) => Err(outcome),
            // Preparar el stage también se interrumpe por plazo o cancelación
            Err(Stop::Problem(error)) => watch.interruption().map_or(Ok(error), Err),
        };
        match problem {
            Err(Outcome::Cancelled) => StageStatus::Cancelled,
            Err(_) => {
                self.problem(stage, format!("superó su límite de {} s", stage.timeout.as_secs()));
                StageStatus::TimedOut
            }
            // Ni con `mode: report`: la comprobación no llegó a hacerse y callarlo daría una seguridad falsa
            Ok(error) => {
                self.problem(stage, error.to_string());
                StageStatus::Failed
            }
        }
    }

    fn problem(&self, stage: &PlannedStage, message: String) {
        (self.on_event)(RunEvent::StageProblem { stage: stage.name.clone(), message });
    }

    /// Separadas por evento, acceso y stage (ADR 0012).
    fn caches(&self, stage: &PlannedStage) -> Result<Caches, EngineError> {
        let scope = format!("{:?}/{:?}/{}", self.event, stage.access, stage.name);
        let cache = |kind: &str| create_cache(cache_name(&self.source.repo_key, &format!("{kind}/{scope}")));
        let tools = stage.image.is_none().then(|| cache("tools")).transpose()?;
        let images = match stage.docker {
            true => ImageCache::claim(cache("images")?)?,
            false => None,
        };
        Ok(Caches { tools, images })
    }

    fn execute(&self, stage: &PlannedStage, caches: &Caches, watch: Watch) -> Result<(), Stop> {
        let volume = &self.resources.name(&stage.name, "workspace");
        self.checkout(stage, volume, watch)?;
        let network = self.start_services(stage, watch)?;
        if let (true, Some(network)) = (stage.docker, &network) {
            self.start_daemon(stage, network, volume, caches.images.as_ref(), watch)?;
        }
        let container = self.start_container(stage, caches, network.as_deref(), watch)?;
        self.install_tools(stage, &container, watch)?;
        for artifact in &stage.consumes {
            self.copy_artifact(&container, artifact, RESTORE, watch)?;
        }
        self.check_services(stage)?;
        let steps = self.run_steps(stage, &container, watch);
        // Un servicio caído a mitad invalida el resultado, haya salido como haya salido
        self.check_services(stage)?;
        // Con `mode: report` los dependientes corren igual: necesitan los artefactos
        let reported = matches!(steps, Err(Stop::StepFailed)) && stage.mode == Mode::Report;
        if !reported {
            return steps.and_then(|()| self.save_artifacts(stage, &container, watch));
        }
        self.save_artifacts(stage, &container, watch)?;
        steps
    }

    fn save_artifacts(&self, stage: &PlannedStage, container: &str, watch: Watch) -> Result<(), Stop> {
        for artifact in &stage.produces {
            self.copy_artifact(container, artifact, SAVE, watch)?;
        }
        Ok(())
    }

    /// `docker run` con las etiquetas de la corrida y del stage.
    pub(crate) fn docker_run(&self, stage: &PlannedStage, args: &[&str]) -> Command {
        let mut run = docker(&["run", "--label", &self.resources.label()]);
        run.args(["--label", &self.resources.stage_label(&stage.name)]).args(args);
        run
    }

    fn checkout(&self, stage: &PlannedStage, volume: &str, watch: Watch) -> Result<(), EngineError> {
        self.resources.create_volume(volume)?;
        let depth = if stage.history == History::Shallow { "--depth 1" } else { "" };
        let script = format!(
            "git init -q . && git fetch -q {depth} file:///source/repo.git refs/heads/vali \
             && git -c advice.detachedHead=false checkout -q --detach FETCH_HEAD"
        );
        let (source, workspace) = (format!("{}:/source:ro", self.source.volume), format!("{volume}:/workspace"));
        let args = ["--rm", "-v", &source, "-v", &workspace, self.base_image, "sh", "-ec", &script];
        checked("la copia limpia del código", self.docker_run(stage, &args), watch)
    }

    /// Un contenedor auxiliar es dueño de la red: todos se ven por `localhost` y por su nombre (ADR 0004).
    /// También la necesita el Docker del stage.
    fn start_services(&self, stage: &PlannedStage, watch: Watch) -> Result<Option<String>, EngineError> {
        if stage.services.is_empty() && !stage.docker {
            return Ok(None);
        }
        let owner = self.resources.name(&stage.name, "net");
        let mut run = self.docker_run(stage, &["-d", "--init", "--name", &owner]);
        for service in &stage.services {
            run.args(["--add-host", &format!("{}:127.0.0.1", service.name)]);
        }
        run.args([self.base_image, "sh", "-c", KEEP_ALIVE]);
        checked("la red del stage", run, watch)?;

        let network = format!("container:{owner}");
        for service in &stage.services {
            let name = self.resources.name(&stage.name, &format!("svc-{}", service.name));
            let mut run = self.docker_run(stage, &["-d", "--name", &name, "--network", &network]);
            for (key, value) in &service.env {
                run.args(["-e", &format!("{key}={value}")]);
            }
            run.arg(&service.image);
            checked(&format!("el servicio '{}'", service.name), run, watch)?;
        }
        for service in &stage.services {
            self.wait_ready(stage, service, watch)?;
        }
        Ok(Some(network))
    }

    fn check_services(&self, stage: &PlannedStage) -> Result<(), EngineError> {
        for service in &stage.services {
            let name = self.resources.name(&stage.name, &format!("svc-{}", service.name));
            if !is_running(&name) {
                let logs = output(docker(&["logs", "--tail", "15", &name])).unwrap_or_default();
                let message = format!("el servicio '{}' se detuvo\n{logs}", service.name);
                return Err(EngineError::Environment(message));
            }
        }
        Ok(())
    }

    fn wait_ready(&self, stage: &PlannedStage, service: &PlannedService, watch: Watch) -> Result<(), EngineError> {
        let Some(ready) = &service.ready else { return Ok(()) };
        let name = self.resources.name(&stage.name, &format!("svc-{}", service.name));
        let limit = Instant::now() + SERVICE_READY_LIMIT;
        loop {
            match checked(
                &format!("el servicio '{}'", service.name),
                docker(&["exec", &name, "sh", "-c", ready]),
                watch,
            ) {
                Ok(()) => return Ok(()),
                Err(EngineError::Cancelled) => return Err(EngineError::Cancelled),
                Err(e) if Instant::now() >= limit || watch.interruption().is_some() => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_secs(1)),
            }
        }
    }

    fn start_container(
        &self,
        stage: &PlannedStage,
        caches: &Caches,
        network: Option<&str>,
        watch: Watch,
    ) -> Result<String, EngineError> {
        let name = self.resources.name(&stage.name, "main");
        let mut run = self.docker_run(stage, &["-d", "--init", "--name", &name, "--user", "0", "--entrypoint", "sh"]);
        let volume = self.resources.name(&stage.name, "workspace");
        run.args(["-w", "/workspace", "-v", &format!("{volume}:/workspace")]);
        // Solo los artefactos que declara, y los ajenos en solo lectura
        let consumed = stage.consumes.iter().map(|a| (a, ":ro"));
        for (artifact, mode) in stage.produces.iter().map(|a| (a, "")).chain(consumed) {
            let source = self.resources.name("art", &artifact.name);
            run.args(["-v", &format!("{source}:/artifacts/{}{mode}", artifact.name)]);
        }
        if let Some(tools) = &caches.tools {
            run.args(["-v", &format!("{tools}:/cache")]);
        }
        if stage.docker {
            let socket = self.resources.name(&stage.name, "socket");
            run.args(["-v", &format!("{socket}:{}", daemon::SOCKET_DIR)]);
            run.args(["-e", &format!("DOCKER_HOST={}", daemon::HOST)]);
        }
        if let Some(network) = network {
            run.args(["--network", network]);
        }
        for (key, value) in self.stage_env(stage) {
            run.args(["-e", &format!("{key}={value}")]);
        }
        run.args([stage.image.as_deref().unwrap_or(self.base_image), "-c", KEEP_ALIVE]);
        checked("el contenedor del stage", run, watch)?;
        Ok(name)
    }

    fn stage_env(&self, stage: &PlannedStage) -> [(&'static str, String); 4] {
        [
            ("CI", "true".into()),
            ("VALI_SHA", self.source.sha.clone()),
            ("VALI_SHORT_SHA", self.source.sha.chars().take(7).collect()),
            // Trivy bloquea su base de datos: dos stages a la vez no pueden compartirla
            ("TRIVY_CACHE_DIR", format!("/cache/trivy/{}", stage.name)),
        ]
    }

    fn install_tools(&self, stage: &PlannedStage, container: &str, watch: Watch) -> Result<(), EngineError> {
        if stage.image.is_some() {
            return Ok(());
        }
        checked("la caché", docker(&["exec", container, "mkdir", "-p", "/cache/terraform"]), watch)?;
        if stage.tools.is_empty() {
            return Ok(());
        }
        let mut install = docker(&["exec", container, "sh", "-ec", INSTALL_TOOLS, "sh"]);
        install.args(stage.tools.iter().map(|(name, version)| format!("{name}@{version}")));
        checked("la instalación de herramientas", install, watch)
    }

    fn copy_artifact(
        &self,
        container: &str,
        artifact: &Artifact,
        script: &str,
        watch: Watch,
    ) -> Result<(), EngineError> {
        let copy = docker(&["exec", container, "sh", "-ec", script, "sh", &artifact.name, &artifact.path]);
        checked(&format!("el artefacto '{}' ({})", artifact.name, artifact.path), copy, watch)
    }

    fn run_steps(&self, stage: &PlannedStage, container: &str, watch: Watch) -> Result<(), Stop> {
        let mut failed = false;
        for step in &stage.steps {
            let ok = self.run_step(stage, step, container, watch)?;
            failed |= !ok;
            if failed && stage.fail_fast {
                break;
            }
        }
        if failed { Err(Stop::StepFailed) } else { Ok(()) }
    }

    fn run_step(&self, stage: &PlannedStage, step: &PlannedStep, container: &str, watch: Watch) -> Result<bool, Stop> {
        let (stage_name, start) = (&stage.name, Instant::now());
        (self.on_event)(RunEvent::StepStarted { stage: stage_name.clone(), step: step.label.clone() });
        let workdir = match &step.working_directory {
            Some(dir) => format!("/workspace/{dir}"),
            None => "/workspace".into(),
        };
        let mut exec = docker(&["exec", "-w", &workdir]);
        for (key, value) in &step.env {
            exec.args(["-e", &format!("{key}={value}")]);
        }
        self.pass_secrets(&mut exec, stage, step)?;
        exec.args([container, "sh", "-ec", &step.script]);
        let on_line = |line| (self.on_event)(RunEvent::Output { stage: stage_name.clone(), line });
        let code = match stream(exec, watch, &on_line)? {
            Outcome::Exited(code) => code,
            interruption => return Err(Stop::Interrupted(interruption)),
        };
        let ok = code == Some(0);
        let access = stage.access;
        let (stage, label) = (stage_name.clone(), step.label.clone());
        (self.on_event)(RunEvent::StepFinished { stage, step: label, ok, elapsed: start.elapsed() });
        // Con acceso no hay comprobaciones que dar por hechas, y la CLI de AWS sale con 254 al fallar
        if !ok && access == Access::None {
            never_checked(code, is_running(container))?;
        }
        Ok(ok)
    }

    /// Por nombre y con el valor en el entorno: nunca en los argumentos. Credenciales solo con acceso.
    fn pass_secrets(&self, exec: &mut Command, stage: &PlannedStage, step: &PlannedStep) -> Result<(), EngineError> {
        if stage.access == Access::None {
            return Ok(());
        }
        let secrets = step.secrets.iter().map(|(variable, name)| {
            let missing = || EngineError::Environment(format!("falta el valor del secreto '{name}'"));
            Ok((variable, self.sensitive.secrets.get(name).ok_or_else(missing)?))
        });
        let secrets = secrets.collect::<Result<Vec<_>, EngineError>>()?;
        let variables = self.variables.into_iter().flatten().chain(&self.sensitive.credentials);
        for (name, value) in variables.chain(secrets) {
            // Cambiaría con qué Docker habla el propio cliente
            if name.starts_with("DOCKER_") || name.eq_ignore_ascii_case("PATH") {
                return Err(EngineError::Environment(format!("'{name}' no sirve como nombre de variable")));
            }
            exec.args(["-e", name]).env(name, value);
        }
        Ok(())
    }
}

/// La caché es de todos los stages: dos instalaciones a la vez dejaban herramientas sin su acceso en el PATH.
const INSTALL_TOOLS: &str = r#"flock /cache/tools.lock sh -ec 'mise use -g -- "$@" && mise reshim' sh "$@""#;
const SAVE: &str = r#"mkdir -p "/artifacts/$1" && cp -a "$2" "/artifacts/$1/content""#;
const RESTORE: &str = r#"mkdir -p "$(dirname "$2")" && rm -rf "$2" && cp -a "/artifacts/$1/content" "$2""#;
