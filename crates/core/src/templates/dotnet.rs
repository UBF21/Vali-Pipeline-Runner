//! .NET.

use serde_json::{Value, json};

use super::{Proposal, step};

#[derive(Debug, Clone, Default)]
pub struct DotnetFacts {
    pub version: String,
    /// Algún proyecto usa `Microsoft.NET.Test.Sdk`.
    pub has_tests: bool,
    pub has_editorconfig: bool,
    /// La solución en la raíz; sin ella `dotnet` busca el proyecto solo.
    pub solution: Option<String>,
}

pub(super) fn quality(dotnet: &DotnetFacts, proposal: &mut Proposal) {
    let target = dotnet.solution.as_ref().map(|s| format!(" '{}'", s.replace('\'', r"'\''"))).unwrap_or_default();
    let mut steps: Vec<Value> = vec![step("Restaurar", format!("dotnet restore{target}"))];
    if dotnet.has_editorconfig {
        steps.push(step("Formato", format!("dotnet format{target} --verify-no-changes --no-restore")));
    } else {
        proposal.omit("Formato", "no hay `.editorconfig`");
    }
    steps.push(step("Build", format!("dotnet build{target} --no-restore")));
    if dotnet.has_tests {
        steps.push(step("Tests", format!("dotnet test{target} --no-build")));
    } else {
        proposal.omit("Tests", "ningún proyecto usa Microsoft.NET.Test.Sdk");
    }
    proposal.add("calidad-dotnet", json!({ "name": "calidad-dotnet", "steps": steps }));
}
