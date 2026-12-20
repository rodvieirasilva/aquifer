//! Declarative resource manifests and their typed specs.

use std::collections::BTreeMap;

use schemars::JsonSchema;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult};

pub const API_VERSION: &str = "rodvieirasilva.github.io/aquifer/v1";

fn default_namespace() -> String {
    "default".into()
}

fn default_api_version() -> String {
    API_VERSION.into()
}

fn default_true() -> bool {
    true
}

fn default_consumer_kind() -> String {
    "service".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Manifest {
    #[serde(rename = "apiVersion", default = "default_api_version")]
    pub api_version: String,
    pub kind: String,
    pub metadata: Metadata,
    #[serde(default)]
    pub spec: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
pub struct Metadata {
    pub name: String,
    #[serde(default = "default_namespace")]
    pub namespace: String,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    Namespace,
    Source,
    Consumer,
    Role,
    Grant,
    Policy,
    Item,
    Flag,
    FederationPeer,
}

impl ResourceKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw
            .to_ascii_lowercase()
            .replace(['_', '-', '/'], "")
            .as_str()
        {
            "namespace" | "namespaces" => Some(Self::Namespace),
            "source" | "sources" => Some(Self::Source),
            "consumer" | "consumers" => Some(Self::Consumer),
            "role" | "roles" => Some(Self::Role),
            "grant" | "grants" => Some(Self::Grant),
            "policy" | "policies" => Some(Self::Policy),
            "item" | "items" => Some(Self::Item),
            "flag" | "flags" => Some(Self::Flag),
            "federationpeer" | "federationpeers" | "peer" | "peers" => Some(Self::FederationPeer),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Namespace => "Namespace",
            Self::Source => "Source",
            Self::Consumer => "Consumer",
            Self::Role => "Role",
            Self::Grant => "Grant",
            Self::Policy => "Policy",
            Self::Item => "Item",
            Self::Flag => "Flag",
            Self::FederationPeer => "FederationPeer",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct SourceSpec {
    #[serde(rename = "type")]
    pub kind: String,
    pub endpoint: Option<String>,
    pub credential_ref: Option<String>,
    pub files: Vec<String>,
    pub prefix: Option<String>,
    pub poll_interval: Option<String>,
    /// `http` (machine API) or `command` (e.g. the Bitwarden CLI).
    pub mode: Option<String>,
    pub command: Vec<String>,
    pub include_process_env: bool,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct ConsumerSpec {
    #[serde(default = "default_consumer_kind")]
    pub kind: String,
    pub roles: Vec<String>,
    pub attributes: BTreeMap<String, Value>,
    pub disabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct GrantSpec {
    pub consumer: Option<String>,
    pub role: Option<String>,
    pub resource: String,
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct PolicySpec {
    pub effect: String,
    pub principal: PrincipalSelector,
    pub action: Vec<String>,
    pub resource: ResourceSelector,
    pub conditions: Vec<Condition>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct PrincipalSelector {
    pub consumers: Vec<String>,
    pub kinds: Vec<String>,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct ResourceSelector {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Condition {
    SourceIpCidr {
        cidrs: Vec<String>,
    },
    TimeWindow {
        start: String,
        end: String,
        #[serde(default)]
        offset_minutes: i32,
    },
    ConsumerKind {
        kinds: Vec<String>,
    },
    AttributeEquals {
        key: String,
        value: Value,
    },
    Source {
        sources: Vec<String>,
    },
    Sensitive {
        value: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct ItemSpec {
    pub source: String,
    pub key: String,
    pub sensitive: bool,
    pub default: Option<Value>,
    pub ttl: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct FlagSpec {
    #[serde(rename = "type")]
    pub kind: String,
    pub default: Value,
    pub variants: BTreeMap<String, Value>,
    pub rules: Vec<FlagRule>,
    pub rollout: Option<Rollout>,
    pub enabled: bool,
}

impl Default for FlagSpec {
    fn default() -> Self {
        Self {
            kind: "boolean".into(),
            default: Value::Bool(false),
            variants: BTreeMap::new(),
            rules: Vec::new(),
            rollout: None,
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct FlagRule {
    pub when: RuleWhen,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct RuleWhen {
    pub consumer_kind: Option<String>,
    pub namespace: Option<String>,
    pub attributes: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct Rollout {
    pub percentage: f64,
    pub value: Value,
    pub bucket_by: Option<String>,
    pub salt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct FederationPeerSpec {
    pub endpoint: String,
    pub credential_ref: Option<String>,
    pub paths: Vec<String>,
    pub direction: String,
    pub ttl: Option<String>,
}

/// Validate a manifest's metadata and typed spec.
pub fn validate(manifest: &Manifest) -> AppResult<ResourceKind> {
    if manifest.api_version != API_VERSION {
        return Err(AppError::BadRequest(format!(
            "unsupported apiVersion '{}', expected '{API_VERSION}'",
            manifest.api_version
        )));
    }
    if manifest.metadata.name.trim().is_empty() {
        return Err(AppError::BadRequest("metadata.name is required".into()));
    }
    let kind = ResourceKind::parse(&manifest.kind)
        .ok_or_else(|| AppError::BadRequest(format!("unknown kind '{}'", manifest.kind)))?;
    match kind {
        ResourceKind::Source => {
            parse_spec::<SourceSpec>(&manifest.spec)?;
        }
        ResourceKind::Consumer => {
            parse_spec::<ConsumerSpec>(&manifest.spec)?;
        }
        ResourceKind::Grant => {
            parse_spec::<GrantSpec>(&manifest.spec)?;
        }
        ResourceKind::Policy => {
            parse_spec::<PolicySpec>(&manifest.spec)?;
        }
        ResourceKind::Item => {
            parse_spec::<ItemSpec>(&manifest.spec)?;
        }
        ResourceKind::Flag => {
            parse_spec::<FlagSpec>(&manifest.spec)?;
        }
        ResourceKind::FederationPeer => {
            parse_spec::<FederationPeerSpec>(&manifest.spec)?;
        }
        ResourceKind::Namespace | ResourceKind::Role => {}
    }
    Ok(kind)
}

pub fn parse_spec<T: DeserializeOwned>(value: &Value) -> AppResult<T> {
    serde_json::from_value(value.clone())
        .map_err(|err| AppError::BadRequest(format!("invalid spec: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_aliases_parse() {
        assert_eq!(ResourceKind::parse("Source"), Some(ResourceKind::Source));
        assert_eq!(ResourceKind::parse("sources"), Some(ResourceKind::Source));
        assert_eq!(
            ResourceKind::parse("federation/peers"),
            Some(ResourceKind::FederationPeer)
        );
        assert_eq!(ResourceKind::parse("nope"), None);
    }

    #[test]
    fn manifest_requires_name_and_version() {
        let mut manifest = Manifest {
            api_version: API_VERSION.into(),
            kind: "Consumer".into(),
            metadata: Metadata {
                name: String::new(),
                namespace: "default".into(),
                labels: Default::default(),
            },
            spec: serde_json::json!({}),
        };
        assert!(validate(&manifest).is_err());
        manifest.metadata.name = "alice".into();
        assert!(validate(&manifest).is_ok());
        manifest.api_version = "v0".into();
        assert!(validate(&manifest).is_err());
    }

    #[test]
    fn flag_spec_defaults() {
        let spec: FlagSpec = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(spec.kind, "boolean");
        assert!(spec.enabled);
    }
}
