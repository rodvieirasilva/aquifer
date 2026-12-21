//! `aquifer` source: read from another Aquifer instance.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::{SecretValue, SourceAdapter, SourceError, SourceHealth, resolve_credential};
use crate::domain::manifest::SourceSpec;

pub struct FederationSource {
    endpoint: String,
    credential_ref: Option<String>,
    paths: Vec<String>,
    tls: crate::config::TlsConfig,
    tls_spec: Option<crate::domain::manifest::TlsSpec>,
}

#[derive(Debug, Serialize)]
struct ReadRequest<'a> {
    paths: &'a [String],
}

#[derive(Debug, Deserialize)]
pub struct ReadResponse {
    #[serde(default)]
    pub entries: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
pub struct Entry {
    pub path: String,
    pub value: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub sensitive: bool,
}

impl FederationSource {
    pub fn new(spec: &SourceSpec, tls: &crate::config::TlsConfig) -> Self {
        Self {
            endpoint: spec.endpoint.clone().unwrap_or_default(),
            credential_ref: spec.credential_ref.clone(),
            paths: spec.paths.clone(),
            tls: tls.clone(),
            tls_spec: spec.tls.clone(),
        }
    }

    fn client(&self) -> Result<reqwest::Client, SourceError> {
        crate::tls::client_builder(&crate::tls::effective(&self.tls, self.tls_spec.as_ref()))
            .map_err(|err| SourceError::Config(err.to_string()))?
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|err| SourceError::Io(err.to_string()))
    }

    fn bearer(&self) -> Result<Option<String>, SourceError> {
        self.credential_ref
            .as_deref()
            .map(resolve_credential)
            .transpose()
    }
}

#[async_trait]
impl SourceAdapter for FederationSource {
    fn kind(&self) -> &str {
        "aquifer"
    }

    async fn probe(&self) -> SourceHealth {
        if self.endpoint.is_empty() {
            return SourceHealth::degraded("federation source requires endpoint");
        }
        let url = format!("{}/healthz", self.endpoint.trim_end_matches('/'));
        let client = match self.client() {
            Ok(c) => c,
            Err(err) => return SourceHealth::degraded(err.to_string()),
        };
        let mut request = client.get(&url);
        if let Ok(Some(token)) = self.bearer() {
            request = request.bearer_auth(token);
        }
        match request.send().await {
            Ok(resp) if resp.status().is_success() => SourceHealth {
                status: "healthy".into(),
                message: Some(url),
            },
            Ok(resp) => SourceHealth::degraded(format!("{url}: HTTP {}", resp.status())),
            Err(err) => SourceHealth::degraded(err.to_string()),
        }
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>, SourceError> {
        // Remote key discovery is deliberately not assumed; configured path
        // prefixes are returned so a bundle can at least ask for them.
        Ok(self
            .paths
            .iter()
            .filter(|path| path.starts_with(prefix))
            .cloned()
            .collect())
    }

    async fn read(&self, key: &str) -> Result<SecretValue, SourceError> {
        if self.endpoint.is_empty() {
            return Err(SourceError::Config(
                "federation source requires endpoint".into(),
            ));
        }
        let url = format!("{}/v1/federation/read", self.endpoint.trim_end_matches('/'));
        let client = self.client()?;
        let paths = vec![key.to_string()];
        let mut request = client
            .post(&url)
            .header("x-aquifer-hop", "1")
            .json(&ReadRequest { paths: &paths });
        if let Some(token) = self.bearer()? {
            request = request.bearer_auth(token);
        }
        let response = request
            .send()
            .await
            .map_err(|err| SourceError::Unavailable(err.to_string()))?;
        if response.status() == reqwest::StatusCode::UNAUTHORIZED
            || response.status() == reqwest::StatusCode::FORBIDDEN
        {
            return Err(SourceError::Unauthorized(url));
        }
        if !response.status().is_success() {
            return Err(SourceError::Unavailable(format!(
                "{url}: HTTP {}",
                response.status()
            )));
        }
        let body: ReadResponse = response
            .json()
            .await
            .map_err(|err| SourceError::Io(err.to_string()))?;
        body.entries
            .into_iter()
            .find(|entry| entry.path == key)
            .map(|entry| {
                let mut secret = SecretValue::new(entry.value);
                secret.sensitive = entry.sensitive;
                secret.version = entry.version;
                secret
            })
            .ok_or_else(|| SourceError::NotFound(key.to_string()))
    }

    async fn snapshot(&self) -> Result<std::collections::BTreeMap<String, String>, SourceError> {
        // Remote change detection is the peer's job; polling must not pull
        // every secret just to hash it.
        Ok(std::collections::BTreeMap::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TlsConfig;
    use crate::domain::manifest::SourceSpec;

    #[test]
    fn list_returns_configured_prefixes() {
        let source = FederationSource::new(
            &SourceSpec {
                endpoint: Some("http://example.invalid".into()),
                paths: vec!["edge/apps".into(), "edge/other".into()],
                ..Default::default()
            },
            &TlsConfig::default(),
        );
        let listed = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(source.list("edge/apps"));
        assert_eq!(listed.unwrap(), vec!["edge/apps"]);
    }

    #[tokio::test]
    async fn reads_entries_from_a_peer() {
        use axum::{
            Json, Router,
            routing::{get, post},
        };
        use serde_json::{Value, json};

        let app = Router::new()
            .route("/healthz", get(|| async { "ok" }))
            .route(
                "/v1/federation/read",
                post(|Json(body): Json<Value>| async move {
                    let path = body["paths"][0].as_str().unwrap().to_string();
                    let entries = if path.starts_with("edge/") {
                        json!([{"path": path, "value": "v", "sensitive": true, "version": "3"}])
                    } else {
                        json!([])
                    };
                    Json(json!({"entries": entries}))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let source = FederationSource::new(
            &SourceSpec {
                endpoint: Some(format!("http://{addr}")),
                paths: vec!["edge/*".into()],
                ..Default::default()
            },
            &TlsConfig::default(),
        );
        let value = source.read("edge/app/token").await.unwrap();
        assert_eq!(value.expose(), "v");
        assert_eq!(value.version.as_deref(), Some("3"));
        assert_eq!(source.probe().await.status, "healthy");
        assert!(source.read("missing").await.is_err());
    }
}
