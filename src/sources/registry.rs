//! Build a source adapter from a stored `Source` resource.

use super::SourceAdapter;
use super::SourceError;
use super::env::EnvSource;
use super::federation::FederationSource;
use super::vaultwarden::VaultwardenSource;
use crate::config::TlsConfig;
use crate::domain::manifest::SourceSpec;
use crate::store::Resource;

pub fn build(resource: &Resource, tls: &TlsConfig) -> Result<Box<dyn SourceAdapter>, SourceError> {
    let spec: SourceSpec = serde_json::from_value(resource.spec.clone())
        .map_err(|err| SourceError::Config(format!("{}: {err}", resource.name)))?;
    match spec.kind.as_str() {
        "env" => Ok(Box::new(EnvSource::new(&spec))),
        "vaultwarden" => Ok(Box::new(VaultwardenSource::new(&spec, tls))),
        "aquifer" | "federation" => Ok(Box::new(FederationSource::new(&spec, tls))),
        other => Err(SourceError::Config(format!(
            "unknown source type '{other}'"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resource(spec: serde_json::Value) -> Resource {
        Resource {
            kind: "Source".into(),
            namespace: "default".into(),
            name: "test".into(),
            spec,
            metadata: serde_json::Value::Null,
            revision: 1,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn builds_known_adapters_and_rejects_unknown() {
        let tls = TlsConfig::default();
        assert!(build(&resource(serde_json::json!({"type": "env"})), &tls).is_ok());
        assert!(build(&resource(serde_json::json!({"type": "vaultwarden"})), &tls).is_ok());
        assert!(build(&resource(serde_json::json!({"type": "aquifer"})), &tls).is_ok());
        assert!(build(&resource(serde_json::json!({"type": "nope"})), &tls).is_err());
        assert!(build(&resource(serde_json::json!(null)), &tls).is_err());
    }
}
