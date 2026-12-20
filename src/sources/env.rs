//! `env` source: process environment plus `.env` files.

use std::collections::BTreeMap;

use async_trait::async_trait;

use super::{SourceAdapter, SourceError, SourceHealth};
use crate::domain::manifest::SourceSpec;

pub struct EnvSource {
    files: Vec<String>,
    include_process_env: bool,
}

impl EnvSource {
    pub fn new(spec: &SourceSpec) -> Self {
        Self {
            files: spec.files.clone(),
            include_process_env: spec.include_process_env,
        }
    }

    fn entries(&self) -> Result<BTreeMap<String, String>, SourceError> {
        let mut out = BTreeMap::new();
        for pattern in &self.files {
            let paths = expand(pattern);
            if paths.is_empty() {
                return Err(SourceError::Unavailable(format!(
                    "no files match {pattern}"
                )));
            }
            for path in paths {
                let text = std::fs::read_to_string(&path)
                    .map_err(|err| SourceError::Io(format!("{path}: {err}")))?;
                for (key, value) in parse_env_file(&text) {
                    out.insert(normalize_key(&key), value);
                }
            }
        }
        if self.include_process_env {
            for (key, value) in std::env::vars() {
                out.insert(normalize_key(&key), value);
            }
        }
        Ok(out)
    }
}

#[async_trait]
impl SourceAdapter for EnvSource {
    fn kind(&self) -> &str {
        "env"
    }

    async fn probe(&self) -> SourceHealth {
        match self.entries() {
            Ok(_) => SourceHealth::healthy(),
            Err(err) => SourceHealth::degraded(err.to_string()),
        }
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>, SourceError> {
        let entries = self.entries()?;
        Ok(entries
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect())
    }

    async fn read(&self, key: &str) -> Result<super::SecretValue, SourceError> {
        let entries = self.entries()?;
        entries
            .get(key)
            .map(|value| super::SecretValue::new(value.clone()))
            .ok_or_else(|| SourceError::NotFound(key.to_string()))
    }
    async fn snapshot(&self) -> Result<std::collections::BTreeMap<String, String>, SourceError> {
        Ok(self
            .entries()?
            .into_iter()
            .map(|(key, value)| (key, super::fingerprint(&value)))
            .collect())
    }
}

fn expand(pattern: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(paths) = glob::glob(pattern) {
        for path in paths.flatten() {
            out.push(path.to_string_lossy().to_string());
        }
    }
    if out.is_empty() && std::path::Path::new(pattern).exists() {
        out.push(pattern.to_string());
    }
    out.sort();
    out
}

/// Lowercase and turn `__` into a path separator:
/// `APPS__BILLING__DB_PASSWORD` -> `apps/billing/db_password`.
pub fn normalize_key(key: &str) -> String {
    key.trim().to_lowercase().replace("__", "/")
}

pub fn parse_env_file(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, raw)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let value = unquote(raw.trim());
        out.insert(key.to_string(), value);
    }
    out
}

fn unquote(raw: &str) -> String {
    if raw.len() >= 2 {
        let bytes = raw.as_bytes();
        let (first, last) = (bytes[0], bytes[raw.len() - 1]);
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            let inner = &raw[1..raw.len() - 1];
            return if first == b'"' {
                inner
                    .replace("\\n", "\n")
                    .replace("\\\"", "\"")
                    .replace("\\\\", "\\")
            } else {
                inner.to_string()
            };
        }
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_files_parse() {
        let parsed = parse_env_file(
            "# comment\nexport APP__DB__PASSWORD=\"s3cret\"\nPLAIN=value\nEMPTY=\nbroken\n",
        );
        assert_eq!(parsed.get("APP__DB__PASSWORD").unwrap(), "s3cret");
        assert_eq!(parsed.get("PLAIN").unwrap(), "value");
        assert_eq!(parsed.get("EMPTY").unwrap(), "");
        assert!(!parsed.contains_key("broken"));
    }

    #[test]
    fn keys_become_paths() {
        assert_eq!(
            normalize_key("APPS__BILLING__DB_PASSWORD"),
            "apps/billing/db_password"
        );
        assert_eq!(normalize_key("  SIMPLE "), "simple");
    }

    #[tokio::test]
    async fn reads_a_dotenv_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".env");
        std::fs::write(&path, "FOO__BAR=baz\n").unwrap();
        let source = EnvSource {
            files: vec![path.to_string_lossy().to_string()],
            include_process_env: false,
        };
        assert_eq!(source.list("").await.unwrap(), vec!["foo/bar"]);
        assert_eq!(source.read("foo/bar").await.unwrap().expose(), "baz");
        assert!(source.read("missing").await.is_err());
    }
}
