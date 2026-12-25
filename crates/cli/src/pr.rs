//! `run --pr`: probar la cabeza del PR y dejar el resultado como estado del commit (ADR 0009).

use vali_core::ports::{CommitState, RepoProvider};

use crate::Exit;

pub struct Check<'a> {
    pub number: u64,
    pub local_sha: &'a str,
    pub context: &'a str,
    pub allow_forks: bool,
}

/// Lo que pasó con la corrida, para el estado.
pub struct Outcome {
    pub exit: Exit,
    pub description: String,
}

/// Publica `pending`, corre y publica el resultado. Sin `pending` publicado no se corre nada.
pub fn check_pull_request(
    provider: &dyn RepoProvider,
    check: &Check,
    run: impl FnOnce() -> Result<Outcome, Exit>,
) -> Result<Exit, Exit> {
    let sha = verify(provider, check)?;
    let publish = |state, description: &str| {
        provider.set_status(&sha, state, check.context, description).map_err(|e| {
            eprintln!("no se pudo publicar el estado en el PR: {e}");
            Exit::NotReady
        })
    };
    publish(CommitState::Pending, "CI local en curso")?;
    match run() {
        Ok(Outcome { exit, description }) => {
            publish(state_of(exit), &description)?;
            Ok(exit)
        }
        Err(exit) => {
            publish(CommitState::Error, "CI local no pudo ejecutarse")?;
            Err(exit)
        }
    }
}

fn state_of(exit: Exit) -> CommitState {
    match exit {
        Exit::Success => CommitState::Success,
        Exit::PipelineFailed => CommitState::Failure,
        _ => CommitState::Error,
    }
}

fn verify(provider: &dyn RepoProvider, check: &Check) -> Result<String, Exit> {
    let pr = provider.pull_request(check.number).map_err(|e| {
        eprintln!("no se pudo leer el PR #{}: {e}", check.number);
        Exit::NotReady
    })?;
    if pr.from_fork && !check.allow_forks {
        eprintln!("El PR #{} viene de un fork y `policy.allowForks` no lo permite.", check.number);
        return Err(Exit::Refused);
    }
    if pr.head_sha != check.local_sha {
        eprintln!("El commit local ({:.7}) no es la cabeza del PR ({:.7}).", check.local_sha, pr.head_sha);
        return Err(Exit::Refused);
    }
    Ok(pr.head_sha)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use vali_core::ports::{PullRequest, RepoError};

    use super::*;

    #[derive(Default)]
    struct Fake {
        fork: bool,
        broken: bool,
        states: RefCell<Vec<CommitState>>,
    }

    impl RepoProvider for Fake {
        fn pull_request(&self, _: u64) -> Result<PullRequest, RepoError> {
            Ok(PullRequest { head_sha: "abc".into(), from_fork: self.fork })
        }
        fn set_status(&self, _: &str, state: CommitState, _: &str, _: &str) -> Result<(), RepoError> {
            if self.broken {
                return Err(RepoError("sin permiso".into()));
            }
            self.states.borrow_mut().push(state);
            Ok(())
        }
        fn variable(&self, _: &str) -> Result<Option<String>, RepoError> {
            Ok(None)
        }
        fn required_checks(&self, _: &str) -> Result<Vec<String>, RepoError> {
            Ok(Vec::new())
        }
    }

    fn check(fake: &Fake, sha: &str, result: Result<Exit, Exit>) -> (Result<Exit, Exit>, bool) {
        let mut ran = false;
        let check = Check { number: 1, local_sha: sha, context: "ci", allow_forks: false };
        let exit = check_pull_request(fake, &check, || {
            ran = true;
            result.map(|exit| Outcome { exit, description: String::new() })
        });
        (exit, ran)
    }

    #[test]
    fn publishes_pending_and_then_the_result() {
        for (result, state) in [
            (Ok(Exit::Success), CommitState::Success),
            (Ok(Exit::PipelineFailed), CommitState::Failure),
            (Ok(Exit::Cancelled), CommitState::Error),
            (Err(Exit::NotReady), CommitState::Error),
        ] {
            let fake = Fake::default();
            assert!(check(&fake, "abc", result).1);
            assert_eq!(*fake.states.borrow(), [CommitState::Pending, state]);
        }
    }

    #[test]
    fn refuses_another_commit_or_a_fork_without_publishing() {
        for (fork, sha) in [(false, "otro"), (true, "abc")] {
            let fake = Fake { fork, ..Fake::default() };
            let (exit, ran) = check(&fake, sha, Ok(Exit::Success));
            assert!(matches!(exit, Err(Exit::Refused)) && !ran);
            assert!(fake.states.borrow().is_empty());
        }
    }

    #[test]
    fn does_not_run_when_the_status_cannot_be_published() {
        let fake = Fake { broken: true, ..Fake::default() };
        let (exit, ran) = check(&fake, "abc", Ok(Exit::Success));
        assert!(matches!(exit, Err(Exit::NotReady)) && !ran);
    }
}
