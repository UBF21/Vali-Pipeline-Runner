//! `infra`: escribe el Terraform inicial de un repo que no tiene ninguno.

use std::path::Path;

use vali_core::ports::RenderedFile;
use vali_core::spec::PipelineSpec;
use vali_provider_aws::scaffold::{Options, scaffold};

use crate::Exit;

pub struct Request<'a> {
    pub port: Option<u16>,
    pub health_path: &'a str,
    pub allow_cidr: Option<&'a str>,
}

pub fn run(repo: &Path, spec: &PipelineSpec, request: &Request) -> Result<Exit, Exit> {
    let refuse = |message: String| {
        eprintln!("{message}");
        Exit::InvalidSpec
    };
    let port = match request.port {
        Some(port) => port,
        None => {
            exposed_port(repo, spec).ok_or_else(|| refuse("ningún Dockerfile declara EXPOSE; usa --port".into()))?
        }
    };
    let options =
        Options { port, health_path: request.health_path.to_owned(), allowed_cidr: request.allow_cidr.map(Into::into) };
    let files = scaffold(spec, &options).map_err(|e| refuse(e.to_string()))?;
    if let Some(found) = existing(repo, &files) {
        eprintln!("ya hay Terraform en {found}: no se escribe nada");
        return Err(Exit::Refused);
    }
    write(repo, &files).map_err(|e| {
        eprintln!("{e}");
        Exit::NotReady
    })?;
    files.iter().for_each(|f| println!("creado: {}", f.path));
    println!(
        "Revisa los archivos y haz commit. Antes del primer despliegue aplica a mano `vali-bootstrap` y después la carpeta de cada ambiente."
    );
    if request.allow_cidr.is_none() {
        println!("Nadie puede entrar al balanceador todavía: añade tu IP en `allowed_cidrs` de cada ambiente.");
    }
    println!("Un balanceador y una tarea Fargate cuestan dinero desde que se aplican.");
    Ok(Exit::Success)
}

/// El primer `EXPOSE` de los Dockerfile de las imágenes del spec.
fn exposed_port(repo: &Path, spec: &PipelineSpec) -> Option<u16> {
    spec.images.iter().find_map(|image| {
        let text = std::fs::read_to_string(repo.join(&image.context).join(&image.dockerfile))
            .or_else(|_| std::fs::read_to_string(repo.join(&image.dockerfile)))
            .ok()?;
        text.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            words.next().filter(|w| w.eq_ignore_ascii_case("EXPOSE"))?;
            words.next()?.split('/').next()?.parse().ok()
        })
    })
}

/// Cualquier `.tf` en una carpeta donde se iba a escribir: ese Terraform es de alguien.
fn existing(repo: &Path, files: &[RenderedFile]) -> Option<String> {
    files.iter().find_map(|file| {
        let folder = repo.join(&file.path).parent()?.to_path_buf();
        let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        let mut terraform = entries.filter(|e| e.path().extension().is_some_and(|x| x == "tf"));
        terraform.next().map(|e| e.path().display().to_string())
    })
}

fn write(repo: &Path, files: &[RenderedFile]) -> Result<(), String> {
    for file in files {
        let path = repo.join(&file.path);
        let failed = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        std::fs::write(&path, &file.content).map_err(failed)?;
    }
    Ok(())
}
