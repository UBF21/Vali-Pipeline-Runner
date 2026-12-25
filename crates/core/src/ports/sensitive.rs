//! Credenciales y secretos de una corrida: se entregan por entorno y se ocultan en la salida.

use std::collections::BTreeMap;
use std::fmt;

const HIDDEN: &str = "***";
/// Ocultar valores más cortos destrozaría la salida sin proteger nada.
const SHORTEST_HIDDEN: usize = 4;

#[derive(Clone, Default)]
pub struct Sensitive {
    /// Variables de la identidad del ambiente, para los stages con acceso.
    pub credentials: BTreeMap<String, String>,
    /// Secretos declarados en el spec, por nombre.
    pub secrets: BTreeMap<String, String>,
}

impl Sensitive {
    pub fn redact(&self, text: &str) -> String {
        let values = self.credentials.values().chain(self.secrets.values());
        // La salida llega línea a línea: un secreto de varias líneas se busca por partes
        let mut parts: Vec<&str> =
            values.flat_map(|v| v.lines()).map(str::trim).filter(|v| v.len() >= SHORTEST_HIDDEN).collect();
        // Primero los largos, para que uno contenido en otro no deje restos
        parts.sort_by_key(|part| std::cmp::Reverse(part.len()));
        parts.iter().fold(text.to_owned(), |text, part| text.replace(part, HIDDEN))
    }
}

/// Solo los nombres: un `{:?}` no debe filtrar nada.
impl fmt::Debug for Sensitive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&String> = self.credentials.keys().chain(self.secrets.keys()).collect();
        write!(f, "Sensitive({names:?})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sensitive() -> Sensitive {
        let secrets = [("A", "clave-larga"), ("B", "clave"), ("PEM", "-----\nMIIabc\n-----"), ("C", "1")];
        let secrets = secrets.into_iter().map(|(k, v)| (k.to_owned(), v.to_owned())).collect();
        Sensitive { credentials: BTreeMap::new(), secrets }
    }

    #[test]
    fn hides_every_value_and_each_line_of_the_long_ones() {
        assert_eq!(sensitive().redact("x clave-larga y clave z MIIabc 1"), "x *** y *** z *** 1");
    }

    #[test]
    fn debug_shows_only_names() {
        assert!(!format!("{:?}", sensitive()).contains("clave"));
    }
}
