//! GitHub a través de `gh`, que ya tiene la sesión del usuario.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;
use vali_core::ports::{CommitState, PullRequest, RepoError, RepoProvider};

pub struct GhCli {
    pub repo: PathBuf,
}

impl GhCli {
    /// `gh` sustituye `{owner}/{repo}` según el remoto de la carpeta.
    fn gh(&self, args: &[&str]) -> Result<String, RepoError> {
        let output = Command::new("gh")
            .args(args)
            .current_dir(&self.repo)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| RepoError(format!("no se pudo ejecutar `gh`: {e}")))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
        }
        Err(RepoError(String::from_utf8_lossy(&output.stderr).trim().to_owned()))
    }

    /// `None` si GitHub responde 404: no existe. Otro fallo (permisos, red) sigue siendo un error.
    fn optional(&self, args: &[&str]) -> Result<Option<String>, RepoError> {
        match self.gh(args) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.0.contains("HTTP 404") => Ok(None),
            Err(error) => Err(error),
        }
    }
}

impl RepoProvider for GhCli {
    fn pull_request(&self, number: u64) -> Result<PullRequest, RepoError> {
        let fields = "headRefOid,isCrossRepository";
        parse_pull_request(&self.gh(&["pr", "view", &number.to_string(), "--json", fields])?)
    }

    fn set_status(&self, sha: &str, state: CommitState, context: &str, description: &str) -> Result<(), RepoError> {
        let state = match state {
            CommitState::Pending => "pending",
            CommitState::Success => "success",
            CommitState::Failure => "failure",
            CommitState::Error => "error",
        };
        // GitHub rechaza descripciones de más de 140 caracteres
        let description: String = description.chars().take(140).collect();
        let fields = [format!("state={state}"), format!("context={context}"), format!("description={description}")];
        let endpoint = format!("repos/{{owner}}/{{repo}}/statuses/{sha}");
        self.gh(&["api", "-X", "POST", &endpoint, "-f", &fields[0], "-f", &fields[1], "-f", &fields[2]]).map(drop)
    }

    fn variable(&self, name: &str) -> Result<Option<String>, RepoError> {
        let endpoint = format!("repos/{{owner}}/{{repo}}/actions/variables/{name}");
        self.optional(&["api", &endpoint, "--jq", ".value"])
    }

    fn required_checks(&self, branch: &str) -> Result<Vec<String>, RepoError> {
        let endpoint = format!("repos/{{owner}}/{{repo}}/branches/{branch}/protection/required_status_checks");
        let checks = self.optional(&["api", &endpoint, "--jq", ".contexts[]"])?;
        Ok(checks.unwrap_or_default().lines().map(str::to_owned).collect())
    }
}

fn parse_pull_request(json: &str) -> Result<PullRequest, RepoError> {
    let value: Value = serde_json::from_str(json).map_err(|e| RepoError(format!("respuesta de `gh` ilegible: {e}")))?;
    let head = value["headRefOid"].as_str();
    let fork = value["isCrossRepository"].as_bool();
    match (head, fork) {
        (Some(head), Some(from_fork)) => Ok(PullRequest { head_sha: head.to_owned(), from_fork }),
        _ => Err(RepoError("la respuesta de `gh` no trae el commit del PR".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_pull_request_and_rejects_incomplete_answers() {
        let pr = parse_pull_request(r#"{"headRefOid":"abc","isCrossRepository":true}"#).unwrap();
        assert_eq!((pr.head_sha.as_str(), pr.from_fork), ("abc", true));
        assert!(parse_pull_request(r#"{"headRefOid":"abc"}"#).is_err());
    }
}
