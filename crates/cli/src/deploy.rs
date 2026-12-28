//! `deploy` y `rollback`: las guardas, la identidad y los secretos antes de escribir en un ambiente.

mod guards;
mod secrets;

use vali_core::plan::{ExecutionPlan, compile_deploy, compile_rollback};
use vali_core::ports::{CloudAccount, ProviderError, Sensitive};
use vali_core::spec::{Environment, PipelineSpec};
use vali_provider_aws::AwsCli;
use vali_provider_azure::AzureCli;
use vali_provider_ssh::SshKey;

use crate::run::{Execution, execute, exit_of, git};
use crate::{DeployArgs, Exit, Location, load_spec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Deploy,
    Rollback,
}

pub fn run(location: &Location, args: &DeployArgs, kind: Kind) -> Result<Exit, Exit> {
    let spec = load_spec(&location.spec_path())?;
    let compile = if kind == Kind::Deploy { compile_deploy } else { compile_rollback };
    let plan = compile(&spec, &args.environment).map_err(|e| {
        eprintln!("{e}");
        Exit::InvalidSpec
    })?;
    let Some(environment) = plan.deployment.as_ref().map(|d| d.environment.clone()) else {
        return Err(Exit::InvalidSpec);
    };

    guards::committed_spec(location)?;
    // Volver atrás no depende del código que haya en la carpeta
    let commit = if kind == Kind::Deploy { Some(guards::deployable_commit(location, &environment)?) } else { None };
    if !args.force_local {
        guards::local_mode(location, &spec)?;
    }
    guards::confirm(&environment, args.confirm.as_deref())?;
    let _lock = guards::lock(&environment)?;

    let account = account(&environment).ok_or(Exit::InvalidSpec)?;
    let sensitive = sensitive(location, &spec, &plan, account.as_ref(), &environment.name)?;
    let action = if kind == Kind::Deploy { "deploy" } else { "rollback" };
    let label = format!("{action} {}", environment.name);
    let execution = Execution {
        jobs: args.jobs,
        verbose: args.verbose,
        commit,
        dirty: false,
        sensitive,
        label,
        cancel_on_stdin: false,
    };
    execute(location, &plan, execution).map(|report| exit_of(&report))
}

/// Con qué se entra al ambiente, según su plataforma.
fn account(environment: &Environment) -> Option<Box<dyn CloudAccount>> {
    let aws = AwsCli::new(environment).map(|a| Box::new(a) as Box<dyn CloudAccount>);
    let azure = || AzureCli::new(environment).map(|a| Box::new(a) as Box<dyn CloudAccount>);
    aws.or_else(|| SshKey::new(environment).map(|s| Box::new(s) as Box<dyn CloudAccount>)).or_else(azure)
}

fn sensitive(
    location: &Location,
    spec: &PipelineSpec,
    plan: &ExecutionPlan,
    account: &dyn CloudAccount,
    environment: &str,
) -> Result<Sensitive, Exit> {
    let credentials = account.credentials().map_err(provider_exit)?;
    let tracked = |path: &str| git(&location.repo, &["ls-files", "--error-unmatch", "--", path]).is_some();
    let source = secrets::Source { repo: &location.repo, environment, account, credentials: &credentials, tracked };
    let secrets = source.read(spec, plan).map_err(provider_exit)?;
    Ok(Sensitive { credentials, secrets })
}

fn provider_exit(error: ProviderError) -> Exit {
    eprintln!("{error}");
    match error {
        ProviderError::Refused(_) => Exit::Refused,
        ProviderError::Unavailable(_) => Exit::NotReady,
    }
}
