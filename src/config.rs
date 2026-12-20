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
    pub events: EventsConfig,
    pub sources: SourcesConfig,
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
pub struct LoggingConfig {
    pub level: String,
    pub format: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1:8766".into(),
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
        assert_eq!(config.server.bind, "127.0.0.1:8766");
        assert_eq!(config.events.heartbeat_seconds, 15);
        assert_eq!(config.token_ttl().as_secs(), 720 * 3600);
    }
}
