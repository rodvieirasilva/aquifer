//! Server configuration: TOML file, environment overrides, defaults.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub auth: AuthConfig,
    pub security: SecurityConfig,
    pub tls: TlsConfig,
    pub events: EventsConfig,
    pub webhooks: WebhooksConfig,
    pub websocket: WebSocketConfig,
    pub protocols: ProtocolsConfig,
    pub sources: SourcesConfig,
    pub audit: AuditConfig,
    pub logging: LoggingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub bind: String,
    pub public_url: String,
    pub web_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DatabaseConfig {
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthConfig {
    pub token_ttl: String,
    pub bootstrap_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SecurityConfig {
    pub master_key_file: PathBuf,
    pub allow_inline_secrets: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EventsConfig {
    pub heartbeat_seconds: u64,
    pub replay_capacity: usize,
    pub resource_poll: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SourcesConfig {
    pub poll_interval: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WebhooksConfig {
    pub enabled: bool,
    /// Per-attempt HTTP timeout.
    pub timeout: String,
    pub retries: u32,
    /// Destination CIDRs a webhook may reach. Empty means any address.
    pub allowed_cidrs: Vec<String>,
}

impl Default for WebhooksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            timeout: "5s".into(),
            retries: 3,
            allowed_cidrs: vec!["0.0.0.0/0".into(), "::/0".into()],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSocketConfig {
    /// Whether `/v1/ws` upgrades. The route exists either way.
    pub enabled: bool,
    /// Interval between server ping frames.
    pub ping_interval: String,
    /// Largest accepted message, e.g. `1mb`.
    pub max_message_size: String,
    /// Origins allowed to upgrade; empty means any origin.
    pub allowed_origins: Vec<String>,
}

impl Default for WebSocketConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            ping_interval: "30s".into(),
            max_message_size: "1mb".into(),
            allowed_origins: Vec::new(),
        }
    }
}

/// Which delivery protocols this instance exposes at all.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProtocolsConfig {
    pub enabled: Vec<String>,
}

pub const DEFAULT_PROTOCOLS: &[&str] = &[
    "http",
    "sse",
    "websocket",
    "mcp-http",
    "mcp-stdio",
    "federation",
    "cli",
];

impl Default for ProtocolsConfig {
    fn default() -> Self {
        Self {
            enabled: DEFAULT_PROTOCOLS.iter().map(|p| p.to_string()).collect(),
        }
    }
}

/// Outbound TLS defaults. Per-resource `tls:` overrides them.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TlsConfig {
    /// Verify upstream certificates. Set false only for trusted homelab hosts.
    pub verify: bool,
    /// PEM CA bundle for private CAs (preferred over `verify = false`).
    pub ca_file: String,
}

impl Default for TlsConfig {
    fn default() -> Self {
        Self {
            verify: true,
            ca_file: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditConfig {
    /// Keep general audit rows for this long.
    pub retention: String,
    /// Keep access rows (read, bundle, policy.check, federation.read).
    pub access_retention: String,
    /// How often the prune loop runs.
    pub prune_interval: String,
}

impl Default for AuditConfig {
    fn default() -> Self {
        Self {
            retention: "365d".into(),
            access_retention: "90d".into(),
            prune_interval: "1h".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LoggingConfig {
    pub level: String,
    pub format: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "0.0.0.0:8766".into(),
            public_url: "http://127.0.0.1:8766".into(),
            web_dir: PathBuf::from("web/dist"),
        }
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            path: PathBuf::from("aquifer.db"),
        }
    }
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            token_ttl: "720h".into(),
            bootstrap_admin: true,
        }
    }
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            master_key_file: PathBuf::from("aquifer.key"),
            allow_inline_secrets: false,
        }
    }
}

impl Default for EventsConfig {
    fn default() -> Self {
        Self {
            heartbeat_seconds: 15,
            replay_capacity: 10_000,
            resource_poll: "1s".into(),
        }
    }
}

impl Default for SourcesConfig {
    fn default() -> Self {
        Self {
            poll_interval: "30s".into(),
        }
    }
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: "info".into(),
            format: "pretty".into(),
        }
    }
}

impl Config {
    /// Load `path` if it exists, then apply environment overrides.
    pub fn load(path: Option<&Path>) -> anyhow::Result<Self> {
        let mut config = match path {
            Some(path) if path.exists() => {
                let text = std::fs::read_to_string(path)?;
                toml::from_str(&text)?
            }
            _ => Self::default(),
        };
        config.apply_env();
        Ok(config)
    }

    fn apply_env(&mut self) {
        if let Ok(v) = std::env::var("AQUIFER_BIND") {
            self.server.bind = v;
        }
        if let Ok(v) = std::env::var("AQUIFER_PUBLIC_URL") {
            self.server.public_url = v;
        }
        if let Ok(v) = std::env::var("AQUIFER_WEB_DIR") {
            self.server.web_dir = PathBuf::from(v);
        }
        if let Ok(v) = std::env::var("AQUIFER_DB") {
            self.database.path = PathBuf::from(v);
        }
        if let Ok(v) = std::env::var("AQUIFER_MASTER_KEY_FILE") {
            self.security.master_key_file = PathBuf::from(v);
        }
        if let Ok(v) = std::env::var("AQUIFER_LOG") {
            self.logging.level = v;
        }
        if let Ok(v) = std::env::var("AQUIFER_LOG_FORMAT") {
            self.logging.format = v;
        }
    }

    pub fn poll_interval(&self) -> std::time::Duration {
        parse_duration(&self.sources.poll_interval).unwrap_or(std::time::Duration::from_secs(30))
    }

    pub fn token_ttl(&self) -> std::time::Duration {
        parse_duration(&self.auth.token_ttl).unwrap_or(std::time::Duration::from_secs(720 * 3600))
    }

    pub fn resource_poll(&self) -> std::time::Duration {
        parse_duration(&self.events.resource_poll).unwrap_or(std::time::Duration::from_secs(1))
    }

    pub fn webhook_timeout(&self) -> std::time::Duration {
        parse_duration(&self.webhooks.timeout).unwrap_or(std::time::Duration::from_secs(5))
    }

    pub fn websocket_ping_interval(&self) -> std::time::Duration {
        parse_duration(&self.websocket.ping_interval).unwrap_or(std::time::Duration::from_secs(30))
    }

    pub fn websocket_max_message_size(&self) -> usize {
        parse_size(&self.websocket.max_message_size).unwrap_or(1024 * 1024)
    }

    /// Whether the global protocol matrix exposes `protocol`.
    pub fn protocol_enabled(&self, protocol: &str) -> bool {
        self.protocols.enabled.iter().any(|p| p == protocol)
    }

    pub fn audit_retention(&self) -> std::time::Duration {
        parse_duration(&self.audit.retention)
            .unwrap_or(std::time::Duration::from_secs(365 * 86_400))
    }

    pub fn access_retention(&self) -> std::time::Duration {
        parse_duration(&self.audit.access_retention)
            .unwrap_or(std::time::Duration::from_secs(90 * 86_400))
    }

    pub fn audit_prune_interval(&self) -> std::time::Duration {
        parse_duration(&self.audit.prune_interval).unwrap_or(std::time::Duration::from_secs(3600))
    }
}

/// Parse durations like `30s`, `5m`, `12h`, `7d`.
pub fn parse_duration(raw: &str) -> Option<std::time::Duration> {
    let raw = raw.trim();
    let (num, unit) = raw.split_at(raw.find(|c: char| !c.is_ascii_digit()).unwrap_or(raw.len()));
    let value: u64 = num.parse().ok()?;
    let seconds = match unit {
        "" | "s" => value,
        "m" => value * 60,
        "h" => value * 3600,
        "d" => value * 86_400,
        _ => return None,
    };
    Some(std::time::Duration::from_secs(seconds))
}

/// Parse byte sizes like `512b`, `64kb`, `1mb`, `2gb`.
pub fn parse_size(raw: &str) -> Option<usize> {
    let raw = raw.trim().to_ascii_lowercase();
    let split = raw.find(|c: char| !c.is_ascii_digit()).unwrap_or(raw.len());
    let (num, unit) = raw.split_at(split);
    let value: u64 = num.parse().ok()?;
    let multiplier: u64 = match unit.trim() {
        "" | "b" => 1,
        "k" | "kb" => 1024,
        "m" | "mb" => 1024 * 1024,
        "g" | "gb" => 1024 * 1024 * 1024,
        _ => return None,
    };
    usize::try_from(value.checked_mul(multiplier)?).ok()
}

/// Create a 32-byte master key (base64url) with 0600 permissions if missing.
pub fn ensure_master_key(path: &Path) -> anyhow::Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    use base64::Engine;
    use rand::Rng;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill(&mut bytes);
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    std::fs::write(path, encoded)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_parse() {
        assert_eq!(parse_duration("30s").unwrap().as_secs(), 30);
        assert_eq!(parse_duration("5m").unwrap().as_secs(), 300);
        assert_eq!(parse_duration("2h").unwrap().as_secs(), 7200);
        assert_eq!(parse_duration("1d").unwrap().as_secs(), 86_400);
        assert!(parse_duration("soon").is_none());
    }

    #[test]
    fn defaults_are_sane() {
        let config = Config::default();
        assert_eq!(config.server.bind, "0.0.0.0:8766");
        assert_eq!(config.events.heartbeat_seconds, 15);
        assert_eq!(config.token_ttl().as_secs(), 720 * 3600);
        assert!(config.websocket.enabled);
        assert_eq!(config.websocket_max_message_size(), 1024 * 1024);
        assert_eq!(config.websocket_ping_interval().as_secs(), 30);
        for protocol in DEFAULT_PROTOCOLS {
            assert!(config.protocol_enabled(protocol), "{protocol}");
        }
        assert!(!config.protocol_enabled("carrier-pigeon"));
    }

    #[test]
    fn sizes_parse() {
        assert_eq!(parse_size("512"), Some(512));
        assert_eq!(parse_size("512b"), Some(512));
        assert_eq!(parse_size("64kb"), Some(64 * 1024));
        assert_eq!(parse_size("1mb"), Some(1024 * 1024));
        assert_eq!(parse_size("2 GB"), Some(2 * 1024 * 1024 * 1024));
        assert!(parse_size("big").is_none());
        assert!(parse_size("1tb").is_none());
    }
}
