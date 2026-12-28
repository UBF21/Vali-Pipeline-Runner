//! Compila el spec a un plan que el motor ejecuta y los dialectos escriben (ADR 0001).

mod actions;
mod aws;
mod azure;
mod deploy;
mod ssh;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

pub use deploy::{Deployment, compile_deploy, compile_rollback};

use crate::spec::{
    Access, Action, Artifact, EnvValue, Environment, Event, History, Mode, PipelineSpec, Registry, Stage, Step,
};

#[derive(Debug, Clone)]
pub struct ExecutionPlan {
    pub name: String,
    pub event: Event,
    pub stages: Vec<PlannedStage>,
    pub omitted: Vec<Omitted>,
    /// Solo en los planes que escriben en un ambiente.
    pub deployment: Option<Deployment>,
}

#[derive(Debug, Clone)]
pub struct Omitted {
    pub stage: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct PlannedStage {
    pub name: String,
    pub access: Access,
    pub depends_on: Vec<String>,
    pub mode: Mode,
    pub fail_fast: bool,
    /// Sin imagen propia se usa la imagen base con `tools`.
    pub image: Option<String>,
    pub tools: BTreeMap<String, String>,
    pub history: History,
    pub services: Vec<PlannedService>,
    pub produces: Vec<Artifact>,
    pub consumes: Vec<Artifact>,
    pub docker: bool,
    pub timeout: Duration,
    pub steps: Vec<PlannedStep>,
}

#[derive(Debug, Clone)]
pub struct PlannedService {
    pub name: String,
    pub image: String,
    pub env: BTreeMap<String, String>,
    pub ready: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlannedStep {
    pub label: String,
    /// Se ejecuta con `sh -e`.
    pub script: String,
    pub env: BTreeMap<String, String>,
    /// Variable y nombre del secreto; el valor lo pone quien ejecuta.
    pub secrets: BTreeMap<String, String>,
    pub working_directory: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("ningún stage corre con ese evento")]
    NothingToRun,
    #[error("'{stage}': '{name}' viene de un ambiente; solo existe al desplegar")]
    EnvNotSupported { stage: String, name: String },
    #[error("no hay un environment '{0}' en el spec")]
    UnknownEnvironment(String),
    #[error("'{0}' tiene deployEnabled en false")]
    DeployDisabled(String),
    #[error("'{0}': `identity`, `registry` y `target` no son de la misma plataforma")]
    UnsupportedPlatform(String),
    #[error("ningún stage de `push` despliega")]
    NothingToDeploy,
    #[error("'{0}': las variables de una migración las define la task definition o el compose del servidor, no `env`")]
    MigrationEnv(String),
    #[error("'{stage}': '{name}' es un secreto y el stage no tiene `access`; no le llegaría")]
    SecretWithoutAccess { stage: String, name: String },
    #[error("el plan no tiene un stage '{0}'")]
    UnknownStage(String),
    #[error("'{stage}': {message}")]
    InvalidStage { stage: String, message: String },
}

impl ExecutionPlan {
    /// Deja el stage, los que dependen de él y los que producen lo que consumen.
    pub fn start_at(&mut self, stage: &str) -> Result<(), PlanError> {
        if !self.stages.iter().any(|s| s.name == stage) {
            return Err(PlanError::UnknownStage(stage.to_owned()));
        }
        let mut kept = BTreeSet::from([stage.to_owned()]);
        loop {
            let needed: Vec<&str> = self
                .stages
                .iter()
                .filter(|s| kept.contains(&s.name))
                .flat_map(|s| &s.consumes)
                .map(|a| a.name.as_str())
                .collect();
            let follows = |s: &&PlannedStage| {
                let after = s.depends_on.iter().any(|d| kept.contains(d));
                after || s.produces.iter().any(|a| needed.contains(&a.name.as_str()))
            };
            let added: Vec<String> = self
                .stages
                .iter()
                .filter(|s| !kept.contains(&s.name))
                .filter(follows)
                .map(|s| s.name.clone())
                .collect();
            if added.is_empty() {
                break;
            }
            kept.extend(added);
        }
        let skipped = self.stages.iter().filter(|s| !kept.contains(&s.name));
        let reason = format!("queda antes de '{stage}' (--from)");
        self.omitted.extend(skipped.map(|s| Omitted { stage: s.name.clone(), reason: reason.clone() }));
        self.stages.retain(|s| kept.contains(&s.name));
        self.stages.iter_mut().for_each(|s| s.depends_on.retain(|d| kept.contains(d)));
        Ok(())
    }
}

pub fn compile(spec: &PipelineSpec, event: Event) -> Result<ExecutionPlan, PlanError> {
    let active: Vec<&Stage> = spec.stages.iter().filter(|s| spec.events_of(s).contains(&event)).collect();
    let omitted = omissions(&active);
    let runs = |stage: &&&Stage| !omitted.iter().any(|o| o.stage == stage.name);
    let stages = active.iter().filter(runs).map(|s| plan_stage(spec, s, None)).collect::<Result<Vec<_>, _>>()?;
    if stages.is_empty() {
        return Err(PlanError::NothingToRun);
    }
    Ok(ExecutionPlan { name: spec.name.clone(), event, stages, omitted, deployment: None })
}

/// Los stages con acceso a la nube aún no corren en local, ni lo que depende de ellos.
fn omissions(active: &[&Stage]) -> Vec<Omitted> {
    let mut omitted: Vec<Omitted> = active
        .iter()
        .filter(|s| s.access != Access::None)
        .map(|s| Omitted {
            stage: s.name.clone(),
            reason: "necesita credenciales: usa `deploy --environment=<ambiente>`".into(),
        })
        .collect();
    loop {
        let is_omitted = |name: &str| omitted.iter().any(|o| o.stage == name);
        let next = active.iter().filter(|s| !is_omitted(&s.name)).find_map(|s| {
            let cause = s.depends_on.iter().find(|d| is_omitted(d))?;
            Some(Omitted { stage: s.name.clone(), reason: format!("depende de '{cause}', omitido") })
        });
        match next {
            Some(stage) => omitted.push(stage),
            None => return omitted,
        }
    }
}

fn plan_stage(spec: &PipelineSpec, stage: &Stage, to: Option<&Deployment>) -> Result<PlannedStage, PlanError> {
    let services = stage.services.iter().map(|service| {
        Ok(PlannedService {
            name: service.name.clone(),
            image: service.image.clone(),
            env: literal_env(stage, &service.env)?,
            ready: service.ready.clone(),
        })
    });
    Ok(PlannedStage {
        name: stage.name.clone(),
        access: stage.access,
        depends_on: stage.depends_on.clone(),
        mode: stage.mode,
        fail_fast: stage.fail_fast,
        image: stage.image.clone(),
        tools: tools(spec, stage, to.map(|d| &d.environment)),
        history: stage.history,
        services: services.collect::<Result<_, _>>()?,
        produces: stage.produces.clone(),
        consumes: stage.consumes.iter().map(|name| artifact(spec, stage, name)).collect::<Result<_, _>>()?,
        docker: stage.docker,
        timeout: Duration::from_secs(stage.timeout_seconds),
        steps: stage.steps.iter().map(|step| plan_step(spec, stage, step, to)).collect::<Result<_, _>>()?,
    })
}

fn tools(spec: &PipelineSpec, stage: &Stage, to: Option<&Environment>) -> BTreeMap<String, String> {
    if stage.image.is_some() {
        return BTreeMap::new();
    }
    let mut tools = spec.tools.clone();
    tools.extend(stage.tools.clone());
    let used = stage.steps.iter().filter_map(|s| s.action);
    for (name, version) in used.filter_map(|a| actions::default_tool(a, to)) {
        tools.entry(name.into()).or_insert_with(|| version.into());
    }
    tools
}

fn artifact(spec: &PipelineSpec, stage: &Stage, name: &str) -> Result<Artifact, PlanError> {
    let produced = spec.stages.iter().flat_map(|s| &s.produces).find(|a| a.name == name);
    produced.cloned().ok_or_else(|| invalid(stage, format!("nadie produce '{name}'")))
}

fn plan_step(
    spec: &PipelineSpec,
    stage: &Stage,
    step: &Step,
    to: Option<&Deployment>,
) -> Result<PlannedStep, PlanError> {
    let script = match (&step.run, step.action) {
        (Some(run), None) => run.clone(),
        (None, Some(action)) => actions::script(spec, step, action, to.map(|d| &d.environment))
            .ok_or_else(|| invalid(stage, format!("{action:?} aún no corre en local")))?,
        _ => return Err(invalid(stage, "cada paso lleva `run` o `action`".into())),
    };
    let label = step.name.clone().or_else(|| step.action.map(|a| format!("{a:?}")));
    let first_line = || script.lines().next().unwrap_or_default().to_owned();
    if step.action == Some(Action::RunMigrations) && !step.env.is_empty() {
        return Err(PlanError::MigrationEnv(stage.name.clone()));
    }
    if let (Some(action), Some(to)) = (step.action, to) {
        actions::supported(action, &to.environment).map_err(|message| invalid(stage, message.to_owned()))?;
    }
    let (env, mut secrets) = step_env(stage, &step.env, to)?;
    secrets.extend(step.action.and_then(|action| registry_password(action, to)));
    Ok(PlannedStep {
        label: label.unwrap_or_else(first_line),
        env,
        secrets,
        working_directory: step.working_directory.clone(),
        script,
    })
}

/// Publicar y lo que se ejecuta en el servidor necesitan entrar al registro privado.
fn registry_password(action: Action, to: Option<&Deployment>) -> Option<(String, String)> {
    let uses = matches!(action, Action::PublishImage | Action::RunMigrations | Action::DeployApp);
    let Registry::Private { password_secret, .. } = &to?.environment.registry else { return None };
    let secret = password_secret.clone().filter(|_| uses)?;
    Some(("VALI_REGISTRY_PASSWORD".into(), secret))
}

type StepEnv = (BTreeMap<String, String>, BTreeMap<String, String>);

/// Sin ambiente solo valen los valores literales.
fn step_env(stage: &Stage, env: &BTreeMap<String, EnvValue>, to: Option<&Deployment>) -> Result<StepEnv, PlanError> {
    let Some(to) = to else { return Ok((literal_env(stage, env)?, BTreeMap::new())) };
    let (mut values, mut secrets) = (BTreeMap::new(), BTreeMap::new());
    for (name, value) in env {
        match value {
            EnvValue::Value(text) => values.insert(name.clone(), text.clone()),
            EnvValue::Var(variable) => {
                let found = to.environment.variables.get(variable);
                let missing = || invalid(stage, format!("'{}' no define '{variable}'", to.environment.name));
                values.insert(name.clone(), found.ok_or_else(missing)?.clone())
            }
            EnvValue::Secret(_) if stage.access == Access::None => {
                return Err(PlanError::SecretWithoutAccess { stage: stage.name.clone(), name: name.clone() });
            }
            EnvValue::Secret(secret) => secrets.insert(name.clone(), secret.clone()),
        };
    }
    Ok((values, secrets))
}

fn literal_env(stage: &Stage, env: &BTreeMap<String, EnvValue>) -> Result<BTreeMap<String, String>, PlanError> {
    let literal = |(name, value): (&String, &EnvValue)| match value {
        EnvValue::Value(text) => Ok((name.clone(), text.clone())),
        EnvValue::Var(_) | EnvValue::Secret(_) => {
            Err(PlanError::EnvNotSupported { stage: stage.name.clone(), name: name.clone() })
        }
    };
    env.iter().map(literal).collect()
}

fn invalid(stage: &Stage, message: String) -> PlanError {
    PlanError::InvalidStage { stage: stage.name.clone(), message }
}
