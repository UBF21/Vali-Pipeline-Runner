//! Reglas del spec (PLANO.md, sección 9). V16 pertenece a los dialectos y llega con ellos.

mod access;
mod naming;
mod references;
mod structure;

use std::fmt;

use crate::spec::PipelineSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[rustfmt::skip]
pub enum Rule {
    V01, V02, V03, V04, V05, V06, V07, V08, V09, V10, V11, V12, V13, V14, V15, V17, V18, V19,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: Rule,
    pub level: Level,
    pub message: String,
}

impl Finding {
    fn error(rule: Rule, message: impl Into<String>) -> Self {
        Self { rule, level: Level::Error, message: message.into() }
    }

    fn warning(rule: Rule, message: impl Into<String>) -> Self {
        Self { rule, level: Level::Warning, message: message.into() }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = match self.level {
            Level::Error => "error",
            Level::Warning => "aviso",
        };
        write!(f, "{level} {:?}: {}", self.rule, self.message)
    }
}

pub fn validate(spec: &PipelineSpec) -> Vec<Finding> {
    let mut findings = Vec::new();
    naming::check(spec, &mut findings);
    structure::check(spec, &mut findings);
    references::check(spec, &mut findings);
    access::check(spec, &mut findings);
    findings
}

pub fn has_errors(findings: &[Finding]) -> bool {
    findings.iter().any(|f| f.level == Level::Error)
}
