//! Vaultwarden source.
//!
//! Two modes:
//! - `http`: a machine API in front of Vaultwarden (for example
//!   `vaultwarden-secrets-api`) returning either a flat map of paths to values
//!   or `{"items": [{"name": "...", "fields": {...}}]}`.
//! - `command`: run a command such as the Bitwarden CLI (`bw list items`) and
//!   parse its JSON. The credential is exposed as `BW_SESSION`.
//!
//! Aquifer does not reimplement the Bitwarden client-side crypto in v0.1.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde_json::Value;

use super::{SecretValue, SourceAdapter, SourceError, SourceHealth, resolve_credential};
use crate::domain::manifest::SourceSpec;

pub struct VaultwardenSource {
    endpoint: Option<String>,
    credential_ref: Option<String>,
    mode: String,
    command: Vec<String>,
    tls: crate::config::TlsConfig,
    tls_spec: Option<crate::domain::manifest::TlsSpec>,
}

impl VaultwardenSource {
    pub fn new(spec: &SourceSpec, tls: &crate::config::TlsConfig) -> Self {
        Self {
            endpoint: spec.endpoint.clone(),
            credential_ref: spec.credential_ref.clone(),
            mode: spec.mode.clone().unwrap_or_else(|| "http".into()),
            command: spec.command.clone(),
            tls: tls.clone(),
            tls_spec: spec.tls.clone(),
        }
    }

    fn credential(&self) -> Result<Option<String>, SourceError> {
        self.credential_ref
            .as_deref()
            .map(resolve_credential)
            .transpose()
    }

    async fn fetch(&self) -> Result<BTreeMap<String, String>, SourceError> {
        match self.mode.as_str() {
            "command" => self.fetch_command().await,
            _ => self.fetch_http().await,
        }
    }

    async fn fetch_http(&self) -> Result<BTreeMap<String, String>, SourceError> {
        let endpoint = self
            .endpoint
            .as_deref()
            .ok_or_else(|| SourceError::Config("vaultwarden source requires endpoint".into()))?;
        let url = format!("{}/items", endpoint.trim_end_matches('/'));
        let client =
            crate::tls::client_builder(&crate::tls::effective(&self.tls, self.tls_spec.as_ref()))
                .map_err(|err| SourceError::Config(err.to_string()))?
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .map_err(|err| SourceError::Io(err.to_string()))?;
        let mut request = client.get(&url);
        if let Some(credential) = self.credential()? {
            request = request.bearer_auth(credential);
        }
        let response = request
            .send()
            .await
            .map_err(|err| SourceError::Unavailable(err.to_string()))?;
        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(SourceError::Unauthorized(url));
        }
        if !response.status().is_success() {
            return Err(SourceError::Unavailable(format!(
                "{url}: HTTP {}",
                response.status()
            )));
        }
        let value: Value = response
            .json()
            .await
            .map_err(|err| SourceError::Io(err.to_string()))?;
        Ok(flatten_vaultwarden_json(&value))
    }

    async fn fetch_command(&self) -> Result<BTreeMap<String, String>, SourceError> {
        let mut command = if self.command.is_empty() {
            vec!["bw".to_string(), "list".to_string(), "items".to_string()]
        } else {
            self.command.clone()
        };
        let program = command.remove(0);
        let mut cmd = tokio::process::Command::new(&program);
        cmd.args(&command);
        if let Some(credential) = self.credential()? {
            cmd.env("BW_SESSION", credential);
        }
        let output = cmd
            .output()
            .await
            .map_err(|err| SourceError::Unavailable(format!("{program}: {err}")))?;
        if !output.status.success() {
            return Err(SourceError::Unavailable(format!(
                "{program} exited with {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        let value: Value = serde_json::from_slice(&output.stdout)
            .map_err(|err| SourceError::Io(format!("invalid JSON from {program}: {err}")))?;
        Ok(flatten_bitwarden_items(&value))
    }
}

#[async_trait]
impl SourceAdapter for VaultwardenSource {
    fn kind(&self) -> &str {
        "vaultwarden"
    }

    async fn probe(&self) -> SourceHealth {
        match self.fetch().await {
            Ok(items) => SourceHealth {
                status: "healthy".into(),
                message: Some(format!("{} items", items.len())),
            },
            Err(err) => SourceHealth::degraded(err.to_string()),
        }
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>, SourceError> {
        Ok(self
            .fetch()
            .await?
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect())
    }

    async fn read(&self, key: &str) -> Result<SecretValue, SourceError> {
        self.fetch()
            .await?
            .get(key)
            .map(|value| SecretValue::new(value.clone()))
            .ok_or_else(|| SourceError::NotFound(key.to_string()))
    }

    async fn snapshot(&self) -> Result<BTreeMap<String, String>, SourceError> {
        Ok(self
            .fetch()
            .await?
            .into_iter()
            .map(|(key, value)| (key, super::fingerprint(&value)))
            .collect())
    }
}

fn join(base: &str, field: &str) -> String {
    let base = base.trim_matches('/');
    if base.is_empty() {
        field.to_string()
    } else {
        format!("{base}/{}", field.trim_matches('/'))
    }
}

fn slug(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .replace([' ', '\t'], "-")
        .replace('/', "-")
}

/// Accept either a flat `{path: value}` object or an items array.
pub fn flatten_vaultwarden_json(value: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(items) = value.get("items").and_then(Value::as_array) {
        for item in items {
            let base = item
                .get("name")
                .and_then(Value::as_str)
                .or_else(|| item.get("id").and_then(Value::as_str))
                .map(slug)
                .unwrap_or_else(|| "item".into());
            if let Some(value) = item.get("value").and_then(Value::as_str) {
                out.insert(base.clone(), value.to_string());
            }
            if let Some(fields) = item.get("fields").and_then(Value::as_object) {
                for (key, value) in fields {
                    if let Some(value) = value.as_str() {
                        out.insert(join(&base, &slug(key)), value.to_string());
                    }
                }
            }
        }
    } else if let Some(object) = value.as_object() {
        for (key, value) in object {
            if let Some(value) = value.as_str() {
                out.insert(key.trim_matches('/').to_string(), value.to_string());
            }
        }
    }
    out
}

/// Flatten `bw list items` output.
pub fn flatten_bitwarden_items(value: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(items) = value.as_array() else {
        return out;
    };
    for item in items {
        let base = item
            .get("name")
            .and_then(Value::as_str)
            .map(slug)
            .unwrap_or_else(|| "item".into());
        if let Some(notes) = item.get("notes").and_then(Value::as_str)
            && !notes.is_empty()
        {
            out.insert(join(&base, "notes"), notes.to_string());
        }
        if let Some(login) = item.get("login") {
            for field in ["username", "password", "totp"] {
                if let Some(value) = login.get(field).and_then(Value::as_str)
                    && !value.is_empty()
                {
                    out.insert(join(&base, field), value.to_string());
                }
            }
        }
        if let Some(fields) = item.get("fields").and_then(Value::as_array) {
            for field in fields {
                let name = field.get("name").and_then(Value::as_str).unwrap_or("field");
                if let Some(value) = field.get("value").and_then(Value::as_str) {
                    out.insert(join(&base, &slug(name)), value.to_string());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TlsConfig;
    use serde_json::json;

    #[test]
    fn flat_http_shape() {
        let items = flatten_vaultwarden_json(&json!({"apps/billing/db/password": "x"}));
        assert_eq!(items.get("apps/billing/db/password").unwrap(), "x");
    }

    #[test]
    fn item_http_shape() {
        let items = flatten_vaultwarden_json(&json!({
            "items": [{"name": "Billing DB", "fields": {"Password": "x", "User": "y"}}]
        }));
        assert_eq!(items.get("billing-db/password").unwrap(), "x");
        assert_eq!(items.get("billing-db/user").unwrap(), "y");
    }

    #[test]
    fn bitwarden_cli_shape() {
        let items = flatten_bitwarden_items(&json!([
            {"name": "Billing DB", "login": {"username": "u", "password": "p"}, "notes": "n",
             "fields": [{"name": "API Key", "value": "k"}]}
        ]));
        assert_eq!(items.get("billing-db/password").unwrap(), "p");
        assert_eq!(items.get("billing-db/username").unwrap(), "u");
        assert_eq!(items.get("billing-db/notes").unwrap(), "n");
        assert_eq!(items.get("billing-db/api-key").unwrap(), "k");
    }

    #[tokio::test]
    async fn command_mode_runs_a_program() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("fake-bw.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\necho '[{\"name\":\"Thing\",\"login\":{\"password\":\"p\"}}]'\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&script).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script, perms).unwrap();
        }
        let spec = SourceSpec {
            kind: "vaultwarden".into(),
            mode: Some("command".into()),
            command: vec![script.to_string_lossy().to_string()],
            ..Default::default()
        };
        let source = VaultwardenSource::new(&spec, &TlsConfig::default());
        assert_eq!(source.read("thing/password").await.unwrap().expose(), "p");
    }

    #[tokio::test]
    async fn http_mode_reads_a_machine_api() {
        use axum::{Json, Router, routing::get};

        let app = Router::new().route("/items", get(|| async { Json(json!({"apps/x/y": "z"})) }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let spec = SourceSpec {
            kind: "vaultwarden".into(),
            endpoint: Some(format!("http://{addr}")),
            ..Default::default()
        };
        let source = VaultwardenSource::new(&spec, &TlsConfig::default());
        assert_eq!(source.read("apps/x/y").await.unwrap().expose(), "z");
        assert_eq!(source.list("").await.unwrap(), vec!["apps/x/y"]);
        assert_eq!(source.probe().await.status, "healthy");
    }

    #[tokio::test]
    async fn http_failures_map_to_source_errors() {
        use axum::{Router, http::StatusCode, routing::get};

        for (status, unauthorized) in [
            (StatusCode::UNAUTHORIZED, true),
            (StatusCode::INTERNAL_SERVER_ERROR, false),
        ] {
            let app = Router::new().route("/items", get(move || async move { status }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

            let source = VaultwardenSource::new(
                &SourceSpec {
                    kind: "vaultwarden".into(),
                    endpoint: Some(format!("http://{addr}")),
                    ..Default::default()
                },
                &TlsConfig::default(),
            );
            let error = source.read("x").await.unwrap_err();
            if unauthorized {
                assert!(matches!(error, SourceError::Unauthorized(_)), "{error}");
            } else {
                assert!(matches!(error, SourceError::Unavailable(_)), "{error}");
            }
            assert_eq!(source.probe().await.status, "degraded");
        }
    }
}
