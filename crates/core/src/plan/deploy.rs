//! Planes que escriben en un ambiente: desplegar y volver a la revisión anterior.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use super::{ExecutionPlan, PlanError, PlannedStage, PlannedStep, actions, aws, azure, plan_stage, ssh};
use crate::spec::{Access, Environment, Event, History, Identity, Mode, PipelineSpec, Registry, Target};

const ROLLBACK_STAGE: &str = "rollback";

/// El ambiente sobre el que se escribe y lo que los scripts saben de él.
#[derive(Debug, Clone)]
pub struct Deployment {
    pub environment: Environment,
    pub variables: BTreeMap<String, String>,
}

/// El pipeline de `push` completo, con los stages que necesitan credenciales.
pub fn compile_deploy(spec: &PipelineSpec, environment: &str) -> Result<ExecutionPlan, PlanError> {
    let deployment = deployment(spec, environment)?;
    let active = spec.stages.iter().filter(|s| spec.events_of(s).contains(&Event::Push));
    let mut stages = active.map(|s| plan_stage(spec, s, Some(&deployment))).collect::<Result<Vec<_>, _>>()?;
    if !stages.iter().any(|s| s.access == Access::Deploy) {
        return Err(PlanError::NothingToDeploy);
    }
    checks_first(&mut stages);
    Ok(plan(spec, stages, deployment))
}

/// Cada stage que despliega espera a todas las comprobaciones, lo diga o no el spec.
fn checks_first(stages: &mut [PlannedStage]) {
    // Las que corren después de desplegar no se pueden esperar
    let mut after: BTreeSet<String> =
        stages.iter().filter(|s| s.access == Access::Deploy).map(|s| s.name.clone()).collect();
    loop {
        let follows = |s: &&PlannedStage| !after.contains(&s.name) && s.depends_on.iter().any(|d| after.contains(d));
        let added: Vec<String> = stages.iter().filter(follows).map(|s| s.name.clone()).collect();
        if added.is_empty() {
            break;
        }
        after.extend(added);
    }
    let checks: Vec<String> = stages
        .iter()
        .filter(|s| s.access == Access::None && !after.contains(&s.name))
        .map(|s| s.name.clone())
        .collect();
    for stage in stages.iter_mut().filter(|s| s.access == Access::Deploy) {
        let missing: Vec<String> = checks.iter().filter(|c| !stage.depends_on.contains(c)).cloned().collect();
        stage.depends_on.extend(missing);
    }
}

pub fn compile_rollback(spec: &PipelineSpec, environment: &str) -> Result<ExecutionPlan, PlanError> {
    let deployment = deployment(spec, environment)?;
    let (script, tools) = match deployment.environment.target {
        Target::SshCompose { .. } => (ssh::rollback(), BTreeMap::new()),
        Target::AzureContainerApp { .. } => (azure::rollback(), BTreeMap::new()),
        Target::AwsEcs { .. } => {
            let (tool, version) = actions::AWS_CLI;
            (aws::rollback(), BTreeMap::from([(tool.into(), version.into())]))
        }
    };
    let step = PlannedStep {
        label: "Revisión anterior".into(),
        script,
        env: BTreeMap::new(),
        secrets: BTreeMap::new(),
        working_directory: None,
    };
    let stage = PlannedStage {
        name: ROLLBACK_STAGE.into(),
        access: Access::Deploy,
        depends_on: Vec::new(),
        mode: Mode::Block,
        fail_fast: true,
        image: None,
        tools,
        history: History::Shallow,
        services: Vec::new(),
        produces: Vec::new(),
        consumes: Vec::new(),
        docker: false,
        timeout: Duration::from_secs(1800),
        steps: vec![step],
    };
    Ok(plan(spec, vec![stage], deployment))
}

fn plan(spec: &PipelineSpec, stages: Vec<PlannedStage>, deployment: Deployment) -> ExecutionPlan {
    let name = spec.name.clone();
    ExecutionPlan { name, event: Event::Push, stages, omitted: Vec::new(), deployment: Some(deployment) }
}

fn deployment(spec: &PipelineSpec, name: &str) -> Result<Deployment, PlanError> {
    let environment = spec.environments.iter().find(|e| e.name == name);
    let environment = environment.ok_or_else(|| PlanError::UnknownEnvironment(name.to_owned()))?;
    if !environment.deploy_enabled {
        return Err(PlanError::DeployDisabled(name.to_owned()));
    }
    let variables = match (&environment.identity, &environment.registry, &environment.target) {
        (
            Identity::Aws { account_id, region, .. },
            Registry::Ecr { repository },
            Target::AwsEcs { cluster, service },
        ) => owned(&[
            ("VALI_AWS_ACCOUNT", account_id),
            ("VALI_AWS_REGION", region),
            ("AWS_REGION", region),
            ("AWS_DEFAULT_REGION", region),
            ("VALI_ECR_REPOSITORY", repository),
            ("VALI_ECS_CLUSTER", cluster),
            ("VALI_ECS_SERVICE", service),
        ]),
        (Identity::Ssh { .. }, Registry::SshTransfer { .. } | Registry::Private { .. }, Target::SshCompose { .. }) => {
            ssh::variables(environment)
        }
        (
            Identity::Azure { subscription_id, .. },
            Registry::Acr { name, repository },
            Target::AzureContainerApp { resource_group, app, migration_job },
        ) => owned(&[
            ("VALI_ARM_URL", "https://management.azure.com"),
            ("VALI_AZURE_SUBSCRIPTION", subscription_id),
            ("VALI_AZURE_GROUP", resource_group),
            ("VALI_AZURE_APP", app),
            ("VALI_AZURE_JOB", migration_job.as_deref().unwrap_or_default()),
            ("VALI_ACR_SERVER", &format!("{}.azurecr.io", name.to_lowercase())),
            ("VALI_ACR_REPOSITORY", repository),
        ]),
        _ => return Err(PlanError::UnsupportedPlatform(name.to_owned())),
    };
    let mut variables: BTreeMap<String, String> = variables;
    variables.insert("VALI_ENVIRONMENT".into(), name.to_owned());
    Ok(Deployment { environment: environment.clone(), variables })
}

fn owned(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
}
