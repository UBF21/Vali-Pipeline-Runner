//! Escribe el plan como un workflow de GitHub Actions que ejecuta los mismos scripts que el motor local (ADR 0001).

mod job;
mod repo;
mod scripts;

use vali_core::plan::PlannedStage;
use vali_core::ports::{DialectError, PipelineDialect, Rendered, RenderedFile};
use vali_core::spec::{Event, PipelineSpec};
use vali_dialect_common::yaml::{Yaml, quote};
use vali_dialect_common::{Job, attributes, collect, is_job_id, provider_variable, spec_texts};

pub use repo::GhCli;
pub use vali_dialect_common::{GENERATED_DIR, HEADER};

pub const WORKFLOW: &str = ".github/workflows/vali-pipeline.yml";
const GATE: &str = "ci-ok";

pub struct GithubActions;

impl PipelineDialect for GithubActions {
    fn render(&self, spec: &PipelineSpec) -> Result<Rendered, DialectError> {
        let (jobs, omitted) = collect(spec)?;
        jobs.iter().try_for_each(|job| check(&job.stage))?;
        let mut files = vec![RenderedFile { path: WORKFLOW.into(), content: workflow(spec, &jobs)? }, attributes()];
        files.extend(jobs.iter().flat_map(|job| scripts::files(&job.stage)));
        Ok(Rendered { files, omitted })
    }
}

/// V16: lo que GitHub no puede expresar igual que el motor local.
fn check(stage: &PlannedStage) -> Result<(), DialectError> {
    let unsupported = |why: &str| Err(DialectError::Unsupported(format!("'{}': {why}", stage.name)));
    if !is_job_id(&stage.name) || stage.name == GATE {
        return unsupported("no sirve como id de job (letras, números, '-' y '_'; `ci-ok` está reservado)");
    }
    // Con un daemon del runner, `-v "$PWD:..."` desde una imagen propia montaría una carpeta vacía
    if stage.image.is_some() && stage.docker {
        return unsupported("`image` junto con `docker: true` no se comporta igual en GitHub");
    }
    let interpreted = |value: &str| value.contains("${{") || value.contains('\n');
    if spec_texts(stage).any(interpreted) {
        return unsupported("GitHub interpretaría un texto con `${{` o con saltos de línea");
    }
    Ok(())
}

fn workflow(spec: &PipelineSpec, jobs: &[Job]) -> Result<String, DialectError> {
    let mut yaml = Yaml::default();
    yaml.line(0, HEADER);
    yaml.line(0, &format!("name: {}", quote(&format!("{} (vali-pipeline)", spec.name))));
    triggers(&mut yaml, spec)?;
    yaml.line(0, "permissions:");
    yaml.line(1, "contents: read");
    yaml.line(0, "jobs:");
    let variable = provider_variable(spec)?;
    jobs.iter().for_each(|j| job::write(&mut yaml, j, spec.triggers.len(), &variable));
    gate(&mut yaml, jobs, &variable);
    Ok(yaml.finish())
}

fn triggers(yaml: &mut Yaml, spec: &PipelineSpec) -> Result<(), DialectError> {
    yaml.line(0, "on:");
    for trigger in &spec.triggers {
        if trigger.branches.iter().any(|b| b.contains('\n')) {
            return Err(DialectError::Unsupported("una rama no puede tener saltos de línea".into()));
        }
        let branches: Vec<String> = trigger.branches.iter().map(|b| quote(b)).collect();
        let name = match trigger.event {
            Event::PullRequest => "pull_request",
            Event::Push => "push",
            Event::Manual => "workflow_dispatch",
        };
        yaml.line(1, &format!("{name}:"));
        if !branches.is_empty() && trigger.event != Event::Manual {
            yaml.line(2, &format!("branches: [{}]", branches.join(", ")));
        }
    }
    Ok(())
}

/// El único check que hay que exigir en la protección de rama.
fn gate(yaml: &mut Yaml, jobs: &[Job], variable: &str) {
    let names: Vec<&str> = jobs.iter().map(|j| j.stage.name.as_str()).collect();
    yaml.line(1, &format!("{GATE}:"));
    yaml.line(2, &format!("needs: [{}]", names.join(", ")));
    yaml.line(2, &format!("if: ${{{{ always() && vars.{variable} != 'local' }}}}"));
    yaml.line(2, "runs-on: ubuntu-latest");
    yaml.line(2, "steps:");
    yaml.line(3, "- name: Todos los stages en verde");
    yaml.line(4, "if: ${{ contains(needs.*.result, 'failure') || contains(needs.*.result, 'cancelled') || !contains(needs.*.result, 'success') }}");
    yaml.line(4, "run: exit 1");
    yaml.line(3, "- run: echo correcto");
}
