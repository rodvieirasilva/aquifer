//! Source adapters: env, Vaultwarden and federated Aquifer instances.

pub mod env;
pub mod federation;
pub mod registry;
pub mod secret;
pub mod vaultwarden;

use async_trait::async_trait;

pub use registry::build;
pub use secret::SecretValue;

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("source unavailable: {0}")]
    Unavailable(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("invalid source config: {0}")]
    Config(String),
    #[error("source I/O error: {0}")]
    Io(String),
}

#[derive(Debug, Clone)]
pub struct SourceHealth {
    pub status: String,
    pub message: Option<String>,
}

impl SourceHealth {
    pub fn healthy() -> Self {
        Self {
            status: "healthy".into(),
            message: None,
        }
    }

    pub fn degraded(message: impl Into<String>) -> Self {
        Self {
            status: "degraded".into(),
            message: Some(message.into()),
        }
    }
}

#[async_trait]
pub trait SourceAdapter: Send + Sync {
    fn kind(&self) -> &str;
    async fn probe(&self) -> SourceHealth;
    async fn list(&self, prefix: &str) -> Result<Vec<String>, SourceError>;
    async fn read(&self, key: &str) -> Result<SecretValue, SourceError>;

    /// Fingerprints of every key, used for change detection without storing
    /// values. Adapters that can fetch everything at once should override it.
    async fn snapshot(&self) -> Result<std::collections::BTreeMap<String, String>, SourceError> {
        let mut out = std::collections::BTreeMap::new();
        for key in self.list("").await? {
            if let Ok(secret) = self.read(&key).await {
                out.insert(key, fingerprint(secret.expose()));
            }
        }
        Ok(out)
    }
}

/// One-way fingerprint of a value. Used for change detection only.
pub fn fingerprint(value: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Resolve `env:NAME` or `file:PATH` credential references. Never log the result.
pub fn resolve_credential(reference: &str) -> Result<String, SourceError> {
    if let Some(name) = reference.strip_prefix("env:") {
        std::env::var(name)
            .map_err(|_| SourceError::Config(format!("environment variable {name} is not set")))
    } else if let Some(path) = reference.strip_prefix("file:") {
        std::fs::read_to_string(path)
            .map(|s| s.trim().to_string())
            .map_err(|err| SourceError::Config(format!("cannot read {path}: {err}")))
    } else {
        Err(SourceError::Config(
            "credential_ref must be env:NAME or file:PATH".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_resolve_from_file_and_reject_plain_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cred");
        std::fs::write(&path, "  s3cret\n").unwrap();
        assert_eq!(
            resolve_credential(&format!("file:{}", path.display())).unwrap(),
            "s3cret"
        );
        assert!(resolve_credential("just-a-value").is_err());
        assert!(resolve_credential("env:AQUIFER_TEST_MISSING_VAR_XYZ").is_err());
    }

    #[test]
    fn fingerprints_are_stable_and_one_way() {
        assert_eq!(fingerprint("value"), fingerprint("value"));
        assert_ne!(fingerprint("value"), fingerprint("other"));
        assert_ne!(fingerprint("value"), "value");
    }
}
