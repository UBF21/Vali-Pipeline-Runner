//! Los scripts que se guardan en el repo y ejecutan tanto GitHub como el motor local.

use vali_core::plan::{PlannedService, PlannedStage};
use vali_core::ports::RenderedFile;

use crate::{GENERATED_DIR, HEADER};

pub fn step_path(stage: &PlannedStage, index: usize) -> String {
    format!("{GENERATED_DIR}/{}/{:02}.sh", stage.name, index + 1)
}

pub fn services_path(stage: &PlannedStage) -> String {
    format!("{GENERATED_DIR}/{}/services.sh", stage.name)
}

pub fn files(stage: &PlannedStage) -> Vec<RenderedFile> {
    let step = |(index, script): (usize, &str)| RenderedFile {
        path: step_path(stage, index),
        content: format!("{HEADER}\n{script}\n"),
    };
    let mut files: Vec<RenderedFile> = stage.steps.iter().map(|s| s.script.as_str()).enumerate().map(step).collect();
    if !stage.services.is_empty() {
        let content: String = stage.services.iter().map(service).collect();
        files.push(RenderedFile { path: services_path(stage), content: format!("{HEADER}\n{content}") });
    }
    files
}

pub fn container_name(service: &PlannedService) -> String {
    format!("vali-svc-{}", service.name)
}

/// En la red del runner, el servicio responde en `localhost` y por su nombre, como en local.
fn service(service: &PlannedService) -> String {
    let name = container_name(service);
    let env: String = service.env.iter().map(|(k, v)| format!(" -e {}", quote(&format!("{k}={v}")))).collect();
    let mut script = format!(
        "echo '127.0.0.1 {host}' | sudo tee -a /etc/hosts >/dev/null\n\
         docker run -d --name {name} --network host{env} {image}\n",
        host = service.name,
        image = quote(&service.image),
    );
    if let Some(ready) = &service.ready {
        script.push_str(&format!(
            "n=0\nuntil docker exec {name} sh -c {ready}; do n=$((n+1)); [ \"$n\" -lt 120 ] || exit 1; sleep 1; done\n",
            ready = quote(ready),
        ));
    }
    script
}

/// Comillas simples de POSIX.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}
