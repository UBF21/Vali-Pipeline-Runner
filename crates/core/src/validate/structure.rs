//! El grafo de stages: V02 (dependencias), V03 (eventos), V12 (artefactos) y V18 (pasos).

use std::collections::HashSet;

use super::{Finding, Rule};
use crate::spec::{PipelineSpec, Stage};

pub(super) fn check(spec: &PipelineSpec, out: &mut Vec<Finding>) {
    for stage in &spec.stages {
        let upstream = upstream(spec, stage);
        dependencies(spec, stage, &upstream, out);
        events(spec, stage, out);
        artifacts(spec, stage, &upstream, out);
        steps(stage, out);
    }
}

/// Todas las dependencias, directas e indirectas. Incluye al propio stage si hay un ciclo.
fn upstream<'a>(spec: &'a PipelineSpec, stage: &'a Stage) -> HashSet<&'a str> {
    let mut found = HashSet::new();
    let mut pending: Vec<&str> = stage.depends_on.iter().map(String::as_str).collect();
    while let Some(name) = pending.pop() {
        if found.insert(name)
            && let Some(next) = spec.stage(name)
        {
            pending.extend(next.depends_on.iter().map(String::as_str));
        }
    }
    found
}

fn dependencies(spec: &PipelineSpec, stage: &Stage, upstream: &HashSet<&str>, out: &mut Vec<Finding>) {
    for name in stage.depends_on.iter().filter(|n| spec.stage(n).is_none()) {
        out.push(Finding::error(Rule::V02, format!("'{}' depende de '{name}', que no existe", stage.name)));
    }
    if upstream.contains(stage.name.as_str()) {
        out.push(Finding::error(Rule::V02, format!("'{}' depende de sí mismo (ciclo)", stage.name)));
    }
}

fn events(spec: &PipelineSpec, stage: &Stage, out: &mut Vec<Finding>) {
    let own = spec.events_of(stage);
    for dependency in stage.depends_on.iter().filter_map(|n| spec.stage(n)) {
        let available = spec.events_of(dependency);
        if !own.iter().all(|e| available.contains(e)) {
            let message = format!("'{}' corre en eventos en los que '{}' no corre", stage.name, dependency.name);
            out.push(Finding::error(Rule::V03, message));
        }
    }
}

fn artifacts(spec: &PipelineSpec, stage: &Stage, upstream: &HashSet<&str>, out: &mut Vec<Finding>) {
    for wanted in &stage.consumes {
        let produced = upstream
            .iter()
            .filter(|name| **name != stage.name)
            .filter_map(|name| spec.stage(name))
            .any(|s| s.produces.iter().any(|a| &a.name == wanted));
        if !produced {
            let message = format!("'{}' consume '{wanted}', que ninguna dependencia produce", stage.name);
            out.push(Finding::error(Rule::V12, message));
        }
    }
}

fn steps(stage: &Stage, out: &mut Vec<Finding>) {
    if stage.steps.is_empty() {
        out.push(Finding::error(
            Rule::V18,
            format!("'{}' no tiene pasos: saldría en verde sin hacer nada", stage.name),
        ));
    }
    let blank = |run: &Option<String>| run.as_deref().is_some_and(|r| r.trim().is_empty());
    let wrong = stage.steps.iter().enumerate().filter(|(_, s)| s.run.is_some() == s.action.is_some() || blank(&s.run));
    for (index, _) in wrong {
        let message = format!("'{}', paso {}: necesita `run` o `action`, exactamente uno", stage.name, index + 1);
        out.push(Finding::error(Rule::V18, message));
    }
}
