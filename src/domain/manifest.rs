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
    /// Free-form extensions; every key must start with `x-` (for example
    /// `x-owner` or `x-cost-center`).
    #[serde(flatten)]
    pub extensions: BTreeMap<String, Value>,
}

impl Metadata {
    /// Serialize for storage, keeping labels and `x-` extensions.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// Rebuild manifest metadata from a stored resource row's metadata JSON.
pub fn metadata_from_stored(name: &str, namespace: &str, stored: &Value) -> Metadata {
    let mut metadata: Metadata = serde_json::from_value(stored.clone()).unwrap_or_default();
    metadata.name = name.to_string();
    metadata.namespace = namespace.to_string();
    metadata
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
    Webhook,
    Retention,
    McpUpstream,
    Schema,
}

impl ResourceKind {
    /// Every kind, in the order used by schemas, export and docs.
    pub const ALL: [ResourceKind; 13] = [
        Self::Namespace,
        Self::Source,
        Self::Consumer,
        Self::Role,
        Self::Grant,
        Self::Policy,
        Self::Item,
        Self::Flag,
        Self::FederationPeer,
        Self::Webhook,
        Self::Retention,
        Self::Schema,
        Self::McpUpstream,
    ];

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
            "webhook" | "webhooks" => Some(Self::Webhook),
            "retention" | "retentions" => Some(Self::Retention),
            "schema" | "schemas" => Some(Self::Schema),
            "mcpupstream" | "mcpupstreams" => Some(Self::McpUpstream),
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
            Self::Webhook => "Webhook",
            Self::Retention => "Retention",
            Self::Schema => "Schema",
            Self::McpUpstream => "McpUpstream",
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
    /// Only emit these event kinds (`item.changed`, `item.*`; empty = all).
    pub events: Vec<String>,
    /// Protocols this source may be delivered over; empty inherits `[protocols]`.
    pub protocols: Vec<String>,
    /// Per-source TLS overrides for outbound connections.
    pub tls: Option<TlsSpec>,
}

/// TLS knobs for one resource. Global defaults live in `[tls]`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct TlsSpec {
    /// Verify the upstream certificate. `false` accepts self-signed certs.
    pub verify: Option<bool>,
    /// PEM CA bundle for private CAs (preferred over disabling verification).
    pub ca_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct ConsumerSpec {
    #[serde(default = "default_consumer_kind")]
    pub kind: String,
    pub roles: Vec<String>,
    pub attributes: BTreeMap<String, Value>,
    pub disabled: bool,
    /// Protocols this identity may use; empty inherits `[protocols]`.
    pub protocols: Vec<String>,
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
    Protocol {
        protocols: Vec<String>,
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
    /// Protocols this item may be delivered over; empty inherits its source.
    pub protocols: Vec<String>,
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
    /// Per-peer TLS overrides for outbound connections.
    pub tls: Option<TlsSpec>,
}

/// Notify an external service when matching Aquifer events happen.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct WebhookSpec {
    pub url: String,
    /// Event kinds, exact or wildcard (`item.changed`, `item.*`, `*`).
    pub events: Vec<String>,
    /// Only notify for paths under this prefix.
    pub prefix: Option<String>,
    /// `env:NAME` or `file:PATH` holding the HMAC signing secret.
    pub credential_ref: Option<String>,
    pub enabled: bool,
    /// Per-webhook override of `[webhooks] timeout`.
    pub timeout: Option<String>,
    /// Per-webhook override of `[webhooks] retries`.
    pub retries: Option<u32>,
    /// Extra request headers; values support `{{event.kind}}`-style placeholders.
    pub headers: std::collections::BTreeMap<String, String>,
    /// JSON payload template using the same placeholders. Empty keeps the
    /// default envelope. The HMAC signature always covers the final body.
    pub payload_template: Option<String>,
    /// Destination CIDRs this webhook may reach; empty uses `[webhooks] allowed_cidrs`.
    pub allowed_cidrs: Vec<String>,
    /// Per-webhook TLS overrides.
    pub tls: Option<TlsSpec>,
}

impl Default for WebhookSpec {
    fn default() -> Self {
        Self {
            url: String::new(),
            events: Vec::new(),
            prefix: None,
            credential_ref: None,
            enabled: true,
            timeout: None,
            retries: None,
            headers: Default::default(),
            payload_template: None,
            allowed_cidrs: Vec::new(),
            tls: None,
        }
    }
}

/// A JSON Schema applied to another resource kind before it is stored.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct SchemaSpec {
    /// Target kind (`Flag`, `Source`, ...) or `*`.
    pub target: String,
    /// Optional name filter: exact, `prefix*` or `*suffix`.
    pub name_pattern: Option<String>,
    /// A JSON Schema (draft 2020-12) validated against the target's spec.
    pub schema: Value,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Per-source/per-event audit retention, overriding `[audit]` defaults.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct RetentionSpec {
    /// Match audit rows by source name.
    pub source: Option<String>,
    /// Match audit rows by action/event (`read`, `policy.check`, `apply`, ...).
    pub event: Option<String>,
    /// Keep duration for general audit rows (`90d`, `12h`).
    pub audit: Option<String>,
    /// Keep duration for access rows (`read`, `bundle`, `policy.check`, `federation.read`).
    pub access: Option<String>,
}

/// An upstream MCP server this instance proxies through policy.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct McpUpstreamSpec {
    /// Upstream JSON-RPC endpoint (`http://` or `https://`).
    pub url: String,
    /// `env:NAME` or `file:PATH` holding a bearer token for the upstream.
    pub credential_ref: Option<String>,
    /// Allowed operations (tool names for `tools/call`, otherwise the
    /// JSON-RPC method). Empty means every operation is allowed by policy.
    pub tools: Vec<String>,
    pub enabled: bool,
}

impl Default for McpUpstreamSpec {
    fn default() -> Self {
        Self {
            url: String::new(),
            credential_ref: None,
            tools: Vec::new(),
            enabled: true,
        }
    }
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
    for key in manifest.metadata.extensions.keys() {
        if !key.starts_with("x-") {
            return Err(AppError::BadRequest(format!(
                "metadata extension '{key}' must start with 'x-'"
            )));
        }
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
        ResourceKind::Webhook => {
            let spec = parse_spec::<WebhookSpec>(&manifest.spec)?;
            if !(spec.url.starts_with("http://") || spec.url.starts_with("https://")) {
                return Err(AppError::BadRequest(
                    "Webhook spec.url must be an http(s) URL".into(),
                ));
            }
            for header in spec.headers.keys() {
                if reserved_header(header) {
                    return Err(AppError::BadRequest(format!(
                        "webhook header '{header}' is reserved"
                    )));
                }
            }
        }
        ResourceKind::Retention => {
            parse_spec::<RetentionSpec>(&manifest.spec)?;
        }
        ResourceKind::Schema => {
            let spec = parse_spec::<SchemaSpec>(&manifest.spec)?;
            if spec.target.is_empty() {
                return Err(AppError::BadRequest(
                    "Schema spec.target is required".into(),
                ));
            }
            crate::schema::validate_jsonschema(&spec.schema)?;
        }
        ResourceKind::McpUpstream => {
            let spec = parse_spec::<McpUpstreamSpec>(&manifest.spec)?;
            if !(spec.url.starts_with("http://") || spec.url.starts_with("https://")) {
                return Err(AppError::BadRequest(
                    "McpUpstream spec.url must be an http(s) URL".into(),
                ));
            }
        }
        ResourceKind::Namespace | ResourceKind::Role => {}
    }
    Ok(kind)
}

pub fn parse_spec<T: DeserializeOwned>(value: &Value) -> AppResult<T> {
    serde_json::from_value(value.clone())
        .map_err(|err| AppError::BadRequest(format!("invalid spec: {err}")))
}

/// Headers Aquifer owns; a webhook may not override them.
pub fn reserved_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "content-type"
            | "content-length"
            | "host"
            | "x-aquifer-event"
            | "x-aquifer-delivery"
            | "x-aquifer-signature"
    )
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
        assert_eq!(
            ResourceKind::parse("mcp-upstream"),
            Some(ResourceKind::McpUpstream)
        );
        assert_eq!(
            ResourceKind::parse("mcpupstreams"),
            Some(ResourceKind::McpUpstream)
        );
        assert_eq!(ResourceKind::McpUpstream.as_str(), "McpUpstream");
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
                ..Default::default()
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

    #[test]
    fn metadata_extensions_must_be_x_prefixed() {
        let mut manifest = Manifest {
            api_version: API_VERSION.into(),
            kind: "Consumer".into(),
            metadata: Metadata {
                name: "alice".into(),
                ..Default::default()
            },
            spec: serde_json::json!({}),
        };
        manifest
            .metadata
            .extensions
            .insert("x-owner".into(), serde_json::json!("platform"));
        assert!(validate(&manifest).is_ok());
        manifest
            .metadata
            .extensions
            .insert("owner".into(), serde_json::json!("platform"));
        assert!(validate(&manifest).is_err());
    }

    #[test]
    fn mcp_upstream_requires_an_http_url_and_defaults_enabled() {
        let spec: McpUpstreamSpec = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(spec.enabled);
        let manifest = |url: &str| Manifest {
            api_version: API_VERSION.into(),
            kind: "McpUpstream".into(),
            metadata: Metadata {
                name: "upstream".into(),
                ..Default::default()
            },
            spec: serde_json::json!({"url": url}),
        };
        assert_eq!(
            validate(&manifest("http://127.0.0.1:9000/mcp")).unwrap(),
            ResourceKind::McpUpstream
        );
        assert!(validate(&manifest("https://mcp.example.com")).is_ok());
        assert!(validate(&manifest("ftp://example.com")).is_err());
    }
}
