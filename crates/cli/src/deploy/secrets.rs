//! Los valores de los secretos que el plan usa. Uno ausente detiene todo antes de empezar.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use vali_core::plan::ExecutionPlan;
use vali_core::ports::{CloudAccount, ProviderError};
use vali_core::spec::{PipelineSpec, SecretSource};

type Values = BTreeMap<String, String>;

pub struct Source<'a, T: Fn(&str) -> bool> {
    pub repo: &'a Path,
    pub environment: &'a str,
    pub account: &'a dyn CloudAccount,
    pub credentials: &'a Values,
    /// Si git sigue ese archivo.
    pub tracked: T,
}

impl<T: Fn(&str) -> bool> Source<'_, T> {
    pub fn read(&self, spec: &PipelineSpec, plan: &ExecutionPlan) -> Result<Values, ProviderError> {
        let steps = plan.stages.iter().flat_map(|s| &s.steps);
        let used: BTreeSet<&String> = steps.flat_map(|s| s.secrets.values()).collect();
        let mut local = None;
        used.into_iter().map(|name| Ok((name.clone(), self.one(spec, name, &mut local)?))).collect()
    }

    fn one(&self, spec: &PipelineSpec, name: &str, local: &mut Option<Values>) -> Result<String, ProviderError> {
        let secret = spec.secrets.iter().find(|s| s.name == name);
        let unknown = || ProviderError::Unavailable(format!("el secreto '{name}' no está declarado"));
        match &secret.ok_or_else(unknown)?.source {
            SecretSource::AwsSecretsManager { id } => self.account.secret(self.credentials, id),
            SecretSource::Native => {
                let values = match local.take() {
                    Some(values) => values,
                    None => self.local_file()?,
                };
                let missing = || ProviderError::Unavailable(format!("falta '{name}' en {}", self.file_name()));
                let value = values.get(name).cloned().ok_or_else(missing);
                *local = Some(values);
                value
            }
            SecretSource::AzureKeyVault { .. } => {
                Err(ProviderError::Unavailable("Azure Key Vault llega en la etapa 0.6".into()))
            }
        }
    }

    fn file_name(&self) -> String {
        format!(".vali-pipeline/secrets.{}.local.env", self.environment)
    }

    fn local_file(&self) -> Result<Values, ProviderError> {
        let name = self.file_name();
        if (self.tracked)(&name) {
            let message = format!("{name} está en git: sácalo y cambia los secretos que contiene");
            return Err(ProviderError::Refused(message));
        }
        let text = std::fs::read_to_string(self.repo.join(&name))
            .map_err(|e| ProviderError::Unavailable(format!("no se pudo leer {name}: {e}")))?;
        Ok(parse(&text))
    }
}

fn parse(text: &str) -> Values {
    let lines = text.lines().map(str::trim).filter(|line| !line.starts_with('#'));
    let pairs = lines.filter_map(|line| line.split_once('='));
    pairs.map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_names_and_values_and_keeps_the_rest_of_the_line() {
        let values = parse("# nota\n\nA=uno\r\n B = dos=tres \nsin igual\n");
        assert_eq!(values.len(), 2);
        assert_eq!((values["A"].as_str(), values["B"].as_str()), ("uno", "dos=tres"));
    }
}
