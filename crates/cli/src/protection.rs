//! GitHub da por bueno un job omitido: en modo local hay que exigir el estado local, no `ci-ok`.

use vali_core::ports::{RepoError, RepoProvider};
use vali_core::spec::{Event, PipelineSpec};

/// Avisos sobre la protección de las ramas que reciben PR. Vacío si todo concuerda.
pub fn warnings(provider: &dyn RepoProvider, spec: &PipelineSpec) -> Result<Vec<String>, RepoError> {
    let variable = spec.policy.provider_variable.as_deref().unwrap_or("CI_PROVIDER");
    let local = provider.variable(variable)?.is_some_and(|value| value.eq_ignore_ascii_case("local"));
    let context = spec.policy.status_context.as_deref().unwrap_or("ci-ok (local)");
    let needed = if local { context } else { "ci-ok" };
    let mode = if local { "local" } else { "github" };

    let mut warnings = Vec::new();
    for branch in spec.triggers.iter().filter(|t| t.event == Event::PullRequest).flat_map(|t| &t.branches) {
        if !provider.required_checks(branch)?.iter().any(|check| check == needed) {
            warnings.push(format!("modo {mode}: la rama '{branch}' no exige `{needed}`; un PR podría pasar sin CI"));
        }
    }
    if spec.triggers.iter().any(|t| t.event == Event::PullRequest && t.branches.is_empty()) {
        warnings.push("el trigger pullRequest no nombra ramas: no se puede comprobar su protección".into());
    }
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use vali_core::ports::{CommitState, PullRequest};

    use super::*;

    struct Fake(&'static str, &'static str);

    impl RepoProvider for Fake {
        fn pull_request(&self, _: u64) -> Result<PullRequest, RepoError> {
            Err(RepoError("no se usa".into()))
        }
        fn set_status(&self, _: &str, _: CommitState, _: &str, _: &str) -> Result<(), RepoError> {
            Ok(())
        }
        fn variable(&self, _: &str) -> Result<Option<String>, RepoError> {
            Ok(Some(self.0.into()))
        }
        fn required_checks(&self, _: &str) -> Result<Vec<String>, RepoError> {
            Ok(vec![self.1.into()])
        }
    }

    #[test]
    fn the_required_check_depends_on_the_mode() {
        let json = r#"{ "schemaVersion": 1, "name": "x", "stages": [],
            "triggers": [{ "event": "pullRequest", "branches": ["main"] }] }"#;
        let spec = PipelineSpec::from_json(json).unwrap();
        let count = |fake| warnings(&fake, &spec).unwrap().len();
        assert_eq!(count(Fake("local", "ci-ok (local)")), 0);
        assert_eq!(count(Fake("github", "ci-ok")), 0);
        assert_eq!(count(Fake("local", "ci-ok")), 1);
        assert_eq!(count(Fake("github", "ci-ok (local)")), 1);
        assert_eq!(count(Fake("Local", "ci-ok")), 1, "GitHub compara sin distinguir mayúsculas");
    }
}
