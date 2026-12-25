//! .NET.

use serde_json::{Value, json};

use super::{Proposal, step};

#[derive(Debug, Clone, Default)]
pub struct DotnetFacts {
    pub version: String,
    /// Algún proyecto usa `Microsoft.NET.Test.Sdk`.
    pub has_tests: bool,
    pub has_editorconfig: bool,
    /// Hay proyectos de test que la solución no incluye: `dotnet test` no los correría.
    pub tests_outside: bool,
    /// Varios proyectos o soluciones y ninguno claro.
    pub ambiguous: bool,
    /// La solución en la raíz; sin ella `dotnet` busca el proyecto solo.
    pub solution: Option<String>,
}

pub(super) fn quality(dotnet: &DotnetFacts, proposal: &mut Proposal) {
    if dotnet.ambiguous {
        return proposal.omit("Calidad de .NET", "hay varios proyectos o soluciones; añade una solución en la raíz");
    }
    if dotnet.tests_outside {
        proposal.omit("Algunos tests", "hay proyectos de test fuera de la solución; inclúyelos en ella");
    }
    let target = dotnet.solution.as_ref().map(|s| format!(" '{}'", s.replace('\'', r"'\''"))).unwrap_or_default();
    let mut steps: Vec<Value> = vec![step("Restaurar", format!("dotnet restore{target}"))];
    if dotnet.has_editorconfig {
        steps.push(step("Formato", format!("dotnet format{target} --verify-no-changes --no-restore")));
    } else {
        proposal.omit("Formato", "no hay `.editorconfig`");
    }
    steps.push(step("Build", format!("dotnet build{target} --no-restore")));
    if dotnet.has_tests {
        let mut tests = step("Tests", format!("dotnet test{target} --no-build"));
        // Los tests de un framework anterior al SDK no tienen su runtime instalado
        tests["env"] = json!({ "DOTNET_ROLL_FORWARD": { "value": "Major" } });
        steps.push(tests);
    } else {
        proposal.omit("Tests", "ningún proyecto usa Microsoft.NET.Test.Sdk");
    }
    proposal.add("calidad-dotnet", json!({ "name": "calidad-dotnet", "steps": steps }));
}
