//! Quién puede escribir y dónde: V07 (ramas), V08, V09 y V17 (acceso), V10 (plataformas) y V11 (VPN).

use std::collections::HashSet;

use super::{Finding, Rule};
use crate::spec::{Access, Environment, Event, Identity, Mode, PipelineSpec, Registry, Runner, Stage, Target};

pub(super) fn check(spec: &PipelineSpec, out: &mut Vec<Finding>) {
    branches(spec, out);
    spec.environments.iter().for_each(|e| platform(e, out));
    for stage in &spec.stages {
        actions(stage, out);
        exposure(spec, stage, out);
    }
}

fn branches(spec: &PipelineSpec, out: &mut Vec<Finding>) {
    let pushed: HashSet<&str> = spec
        .triggers
        .iter()
        .filter(|t| t.event == Event::Push)
        .flat_map(|t| t.branches.iter().map(String::as_str))
        .collect();
    let mut seen = HashSet::new();
    for environment in &spec.environments {
        let (name, branch) = (&environment.name, environment.branch.as_str());
        // La rama llega a `git fetch`: no puede leerse como una opción ni como un refspec
        if branch.starts_with('-') || branch.contains(':') {
            out.push(Finding::error(Rule::V07, format!("'{branch}' no es un nombre de rama")));
        }
        if !seen.insert(branch) {
            out.push(Finding::error(Rule::V07, format!("la rama '{branch}' está en más de un environment")));
        }
        if !pushed.contains(branch) {
            let message = format!("'{name}' nunca se desplegaría: '{branch}' no está en el trigger push");
            out.push(Finding::error(Rule::V07, message));
        }
    }
}

fn platform(environment: &Environment, out: &mut Vec<Finding>) {
    let compatible = matches!(
        (&environment.identity, &environment.registry, &environment.target),
        (Identity::Aws { .. }, Registry::Ecr { .. }, Target::AwsEcs { .. })
            | (Identity::Azure { .. }, Registry::Acr { .. }, Target::AzureContainerApp { .. })
            | (
                Identity::Ssh { .. },
                Registry::SshTransfer { .. } | Registry::Private { .. },
                Target::SshCompose { .. }
            )
    );
    if !compatible {
        let message = format!("'{}': identity, registry y target no son de la misma plataforma", environment.name);
        out.push(Finding::error(Rule::V10, message));
    }
}

fn actions(stage: &Stage, out: &mut Vec<Finding>) {
    for action in stage.steps.iter().filter_map(|s| s.action) {
        let needed = action.required_access();
        if needed != Access::None && needed != stage.access {
            let message = format!("'{}': {action:?} necesita access {needed:?}", stage.name);
            out.push(Finding::error(Rule::V08, message));
        }
    }
}

fn exposure(spec: &PipelineSpec, stage: &Stage, out: &mut Vec<Finding>) {
    if stage.mode == Mode::Report && stage.access != Access::None {
        let message = format!("'{}': `mode: report` solo vale para comprobaciones sin acceso", stage.name);
        out.push(Finding::error(Rule::V17, message));
    }
    // Tras un escaneo o una migración fallidos no se sigue escribiendo
    if !stage.fail_fast && stage.access != Access::None {
        let message = format!("'{}': `failFast: false` solo vale para comprobaciones sin acceso", stage.name);
        out.push(Finding::error(Rule::V17, message));
    }
    if stage.access != Access::Deploy {
        return;
    }
    if spec.events_of(stage).contains(&Event::PullRequest) {
        let message = format!("'{}' daría credenciales de despliegue a un PR", stage.name);
        out.push(Finding::error(Rule::V09, message));
    }
    if spec.environments.iter().any(needs_vpn) && stage.runner != Runner::Local {
        let message = format!("'{}': un destino con VPN exige `runner: local`", stage.name);
        out.push(Finding::error(Rule::V11, message));
    }
}

fn needs_vpn(environment: &Environment) -> bool {
    matches!(environment.identity, Identity::Ssh { requires_vpn: true, .. })
}
