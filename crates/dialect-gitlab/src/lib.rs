//! Escribe el plan como `.gitlab-ci.yml` que ejecuta los mismos scripts que el motor local (ADR 0001).

mod job;

use vali_core::plan::PlannedStage;
use vali_core::ports::{DialectError, PipelineDialect, Rendered, RenderedFile};
use vali_core::spec::PipelineSpec;
use vali_dialect_common::yaml::{Yaml, quote};
use vali_dialect_common::{HEADER, Job, attributes, collect, is_job_id, provider_variable, spec_texts, step_files};

pub const PIPELINE: &str = ".gitlab-ci.yml";

/// Palabras que GitLab lee como configuración y no como un job.
const RESERVED: [&str; 14] = [
    "after_script",
    "before_script",
    "cache",
    "default",
    "false",
    "image",
    "include",
    "nil",
    "pages",
    "services",
    "stages",
    "true",
    "variables",
    "workflow",
];

pub struct GitlabCi;

impl PipelineDialect for GitlabCi {
    fn render(&self, spec: &PipelineSpec) -> Result<Rendered, DialectError> {
        let (jobs, omitted) = collect(spec)?;
        jobs.iter().try_for_each(|job| check(&job.stage))?;
        check_branches(spec)?;
        let pipeline = RenderedFile { path: PIPELINE.into(), content: pipeline(spec, &jobs)? };
        let mut files = vec![pipeline, attributes()];
        files.extend(jobs.iter().flat_map(|job| step_files(&job.stage)));
        Ok(Rendered { files, omitted })
    }
}

/// V16: lo que GitLab no puede expresar igual que el motor local.
fn check(stage: &PlannedStage) -> Result<(), DialectError> {
    let unsupported = |why: &str| Err(DialectError::Unsupported(format!("'{}': {why}", stage.name)));
    if !is_job_id(&stage.name) || RESERVED.contains(&stage.name.as_str()) {
        return unsupported("no sirve como nombre de job (letras, números, '-' y '_'; hay palabras reservadas)");
    }
    let interpreted = |value: &str| value.contains("$[[") || value.contains('\n');
    let services = stage.services.iter().flat_map(|s| s.env.values().chain([&s.image]));
    let mut images = stage.services.iter().map(|s| &s.image).chain(&stage.image);
    let expanded = images.any(|image| image.contains('$'));
    if expanded || spec_texts(stage).chain(services.map(String::as_str)).any(interpreted) {
        return unsupported("GitLab interpretaría un texto con `$[[` o con saltos de línea");
    }
    let local = |text: &str| text.contains("localhost") || text.contains("127.0.0.1");
    let mut used = stage.steps.iter().flat_map(|s| s.env.values().chain([&s.script]));
    if !stage.services.is_empty() && used.any(|text| local(text)) {
        return unsupported("en GitLab un servicio responde por su nombre, no en localhost");
    }
    Ok(())
}

/// Las ramas van dentro de una expresión de `rules`, donde un patrón se compararía literalmente.
fn check_branches(spec: &PipelineSpec) -> Result<(), DialectError> {
    let invalid = |b: &&String| b.contains(['*', '?', '"', '\\', '$', '\n']);
    match spec.triggers.iter().flat_map(|t| &t.branches).find(invalid) {
        Some(branch) => Err(DialectError::Unsupported(format!("la rama '{branch}' es un patrón o no se puede citar"))),
        None => Ok(()),
    }
}

fn pipeline(spec: &PipelineSpec, jobs: &[Job]) -> Result<String, DialectError> {
    let variable = provider_variable(spec)?;
    let mut yaml = Yaml::default();
    yaml.line(0, HEADER);
    yaml.line(0, &format!("# {}", quote(&spec.name.replace('\n', " "))));
    jobs.iter().for_each(|j| job::write(&mut yaml, spec, j, jobs, &variable));
    Ok(yaml.finish())
}
