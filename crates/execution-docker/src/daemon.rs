//! Cada stage con `docker: true` usa un Docker propio: lo que un paso cree muere con él (ADR 0012).

use std::fs::File;
use std::time::{Duration, Instant};

use vali_core::plan::PlannedStage;
use vali_core::ports::EngineError;

use crate::process::{Watch, checked};
use crate::resources::{docker, try_exclusive};
use crate::stage::StageRunner;

const IMAGE: &str = "docker:29-dind";
/// Carpeta, compartida solo entre el daemon y su stage, donde vive el socket.
pub const SOCKET_DIR: &str = "/run/vali";
pub const HOST: &str = "unix:///run/vali/docker.sock";
const START_LIMIT: Duration = Duration::from_secs(90);
/// Restos que la caché de imágenes conservaría de una corrida anterior o interrumpida.
const SWEEP: &str = "docker ps -aq | xargs -r docker rm -f -v >/dev/null && docker volume prune -af >/dev/null \
    && docker network prune -f >/dev/null && docker image prune -f >/dev/null";

/// Caché de imágenes de un stage. El candado impide que dos daemons usen el mismo volumen.
pub struct ImageCache {
    volume: String,
    _lock: File,
}

impl ImageCache {
    /// `None` si otra corrida la está usando: esta irá sin caché.
    pub fn claim(volume: String) -> Result<Option<Self>, EngineError> {
        let lock = try_exclusive(&format!("{volume}.lock"))?;
        Ok(lock.map(|lock| Self { volume, _lock: lock }))
    }
}

impl StageRunner<'_> {
    pub(crate) fn start_daemon(
        &self,
        stage: &PlannedStage,
        network: &str,
        workspace: &str,
        cache: Option<&ImageCache>,
        watch: Watch,
    ) -> Result<(), EngineError> {
        let socket = self.resources.name(&stage.name, "socket");
        self.resources.create_volume(&socket)?;
        let name = self.resources.name(&stage.name, "docker");
        let mut run = self.docker_run(stage, &["-d", "--privileged", "--name", &name, "--network", network]);
        run.args(["-v", &format!("{socket}:{SOCKET_DIR}")]);
        // La misma ruta que en el stage: así `docker run -v "$PWD:..."` monta el código
        run.args(["-v", &format!("{workspace}:/workspace")]);
        if let Some(cache) = cache {
            run.args(["-v", &format!("{}:/var/lib/docker", cache.volume)]);
        }
        run.args([IMAGE, "dockerd", &format!("--host={HOST}")]);
        checked("el Docker del stage", run, watch)?;
        self.wait_daemon(&name, watch)?;
        checked("la limpieza del Docker del stage", docker(&["exec", "-e", &host(), &name, "sh", "-ec", SWEEP]), watch)
    }

    fn wait_daemon(&self, name: &str, watch: Watch) -> Result<(), EngineError> {
        let limit = Instant::now() + START_LIMIT;
        loop {
            let ping = docker(&["exec", "-e", &host(), name, "docker", "info"]);
            let Err(error) = checked("el Docker del stage", ping, watch) else { return Ok(()) };
            let give_up = Instant::now() >= limit || watch.interruption().is_some();
            if give_up || matches!(error, EngineError::Cancelled) {
                return Err(error);
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

fn host() -> String {
    format!("DOCKER_HOST={HOST}")
}
