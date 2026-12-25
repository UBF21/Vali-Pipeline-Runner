//! Contenedores, volúmenes e imágenes de una corrida. Se marcan con etiquetas para borrarlos siempre.

use std::fs::{File, TryLockError};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use vali_core::ports::EngineError;

use crate::process::{command, output};

const RUN_LABEL: &str = "vali-pipeline.run";
const STAGE_LABEL: &str = "vali-pipeline.stage";
const CACHE_LABEL: &str = "vali-pipeline.cache";

pub fn docker(args: &[&str]) -> Command {
    let mut docker = command("docker");
    docker.args(args);
    docker
}

/// Borra lo suyo al soltarse, aunque la corrida termine con un error.
pub struct RunResources {
    pub id: String,
    cleaned: bool,
}

impl RunResources {
    pub fn new() -> Self {
        let millis = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        Self { id: format!("{millis:x}-{:x}", std::process::id()), cleaned: false }
    }

    pub fn label(&self) -> String {
        format!("{RUN_LABEL}={}", self.id)
    }

    pub fn name(&self, stage: &str, role: &str) -> String {
        format!("vali-{}-{stage}-{role}", self.id)
    }

    pub fn stage_label(&self, stage: &str) -> String {
        format!("{STAGE_LABEL}={}-{stage}", self.id)
    }

    pub fn create_volume(&self, name: &str) -> Result<(), EngineError> {
        output(docker(&["volume", "create", "--label", &self.label(), name])).map(drop)
    }

    /// Libera el disco de un stage sin esperar al final de la corrida.
    pub fn release_stage(&self, stage: &str, volume: &str) -> Result<(), EngineError> {
        remove_containers(&self.stage_label(stage))?;
        output(docker(&["volume", "rm", "-f", volume])).map(drop)
    }

    pub fn clean(mut self) -> Result<(), EngineError> {
        self.cleaned = true;
        remove_all(&self.label()).map(drop)
    }
}

impl Drop for RunResources {
    fn drop(&mut self) {
        if !self.cleaned {
            // Ya se está devolviendo un error; si esto también falla, queda `vali-pipeline clean`
            let _ = remove_all(&self.label());
        }
    }
}

/// Volumen persistente de herramientas y dependencias, uno por repo.
pub fn cache_volume(repo_key: &str) -> Result<String, EngineError> {
    let name = format!("vali-pipeline-cache-{:016x}", fnv1a(repo_key.as_bytes()));
    output(docker(&["volume", "create", "--label", &format!("{CACHE_LABEL}=true"), &name]))?;
    Ok(name)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Removed {
    pub containers: usize,
    pub volumes: usize,
    pub images: usize,
}

/// Restos de cualquier corrida. También corta las que estén en curso.
pub fn clean_leftovers(with_cache: bool) -> Result<Removed, EngineError> {
    let mut removed = remove_all(RUN_LABEL)?;
    if with_cache {
        removed.volumes += remove_volumes(CACHE_LABEL)?;
    }
    Ok(removed)
}

fn lock_file() -> Result<File, EngineError> {
    let path = std::env::temp_dir().join("vali-pipeline.lock");
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| EngineError::Environment(format!("no se pudo abrir {}: {e}", path.display())))
}

/// Cada corrida lo mantiene mientras vive. El sistema lo libera aunque el proceso muera.
pub fn lock_for_run() -> Result<File, EngineError> {
    let file = lock_file()?;
    file.lock_shared().map_err(|e| EngineError::Environment(format!("no se pudo marcar la corrida: {e}")))?;
    Ok(file)
}

/// `None` si hay alguna corrida viva.
pub fn lock_for_cleaning() -> Result<Option<File>, EngineError> {
    let file = lock_file()?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(EngineError::Environment(format!("no se pudo comprobar: {e}"))),
    }
}

fn remove_all(label: &str) -> Result<Removed, EngineError> {
    let containers = remove_containers(label)?;
    let volumes = remove_volumes(label)?;
    let images = remove(&["rmi", "-f"], list(&["images", "-q", "--filter", &format!("label={label}")])?)?;
    Ok(Removed { containers, volumes, images })
}

fn remove_containers(label: &str) -> Result<usize, EngineError> {
    remove(&["rm", "-f", "-v"], list(&["ps", "-aq", "--filter", &format!("label={label}")])?)
}

fn remove_volumes(label: &str) -> Result<usize, EngineError> {
    remove(&["volume", "rm", "-f"], list(&["volume", "ls", "-q", "--filter", &format!("label={label}")])?)
}

fn list(args: &[&str]) -> Result<Vec<String>, EngineError> {
    let mut ids: Vec<String> = output(docker(args))?.lines().map(str::to_owned).collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

fn remove(args: &[&str], ids: Vec<String>) -> Result<usize, EngineError> {
    if !ids.is_empty() {
        let mut command = docker(args);
        command.args(&ids);
        output(command)?;
    }
    Ok(ids.len())
}

/// Hash estable entre versiones de Rust; no protege nada, solo da nombres cortos.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_run_blocks_cleaning() {
        let run = lock_for_run().unwrap();
        assert!(lock_for_cleaning().unwrap().is_none());
        drop(run);
        assert!(lock_for_cleaning().unwrap().is_some());
    }
}
