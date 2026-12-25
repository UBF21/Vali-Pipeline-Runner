//! Emisor mínimo de YAML: líneas con sangría y escalares entre comillas simples.

#[derive(Default)]
pub struct Yaml {
    text: String,
}

impl Yaml {
    pub fn line(&mut self, level: usize, content: &str) {
        self.text.push_str(&"  ".repeat(level));
        self.text.push_str(content);
        self.text.push('\n');
    }

    /// `run: |` con cada línea del comando a la sangría siguiente.
    pub fn block(&mut self, level: usize, key: &str, content: &str) {
        self.line(level, &format!("{key}: |"));
        content.lines().for_each(|line| self.line(level + 1, line));
    }

    pub fn finish(self) -> String {
        self.text
    }
}

pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
