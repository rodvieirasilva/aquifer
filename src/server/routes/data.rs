//! Secret and configuration delivery: batch read and per-consumer bundle.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Query, State};
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::domain::manifest::{ItemSpec, SourceSpec};
use crate::error::{AppError, AppResult};
use crate::policy::{AccessRequest, Context, Decision, Principal, ResourceRef, authorize};
use crate::server::auth::{
    principal_for_consumer, principal_from_auth, require_admin, require_protocol,
};
use crate::server::routes::audit;
use crate::server::state::AppState;
use crate::sources::{SourceAdapter, build as build_source};
use crate::store::Resource;

#[derive(Debug, Deserialize)]
pub struct ReadRequest {
    pub paths: Vec<String>,
    pub reason: Option<String>,
    /// Caller-supplied audit tags (`team=platform`), never secret values.
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
    /// Admin-only impersonation for tests and the WebUI preview.
    pub consumer: Option<String>,
    pub namespace: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ReadEntry {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub sensitive: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub allowed: bool,
    pub reason: String,
}

pub struct Resolved {
    pub source: Resource,
    pub key: String,
    pub sensitive: bool,
    /// Per-item protocol list; empty inherits the source and global matrix.
    pub protocols: Vec<String>,
}

pub async fn read(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<ReadRequest>,
) -> AppResult<Json<Value>> {
    require_protocol(&state, &auth, "http")?;
    if body.paths.len() > 100 {
        return Err(AppError::BadRequest("at most 100 paths per request".into()));
    }
    let principal = principal_for_request(
        &state,
        &auth,
        body.consumer.as_deref(),
        body.namespace.as_deref(),
    )?;
    let mut entries = Vec::new();
    for path in &body.paths {
        entries.push(
            read_entry(
                &state,
                &auth,
                &principal,
                path,
                addr.ip(),
                body.reason.as_deref(),
                &body.tags,
                "http",
            )
            .await,
        );
    }
    Ok(Json(json!({"entries": entries})))
}

#[derive(Debug, Deserialize, Default)]
pub struct BundleQuery {
    pub consumer: Option<String>,
    pub namespace: Option<String>,
    pub prefix: Option<String>,
    pub limit: Option<usize>,
}

pub async fn bundle(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(query): Query<BundleQuery>,
) -> AppResult<Json<Value>> {
    require_protocol(&state, &auth, "http")?;
    let principal = principal_for_request(
        &state,
        &auth,
        query.consumer.as_deref(),
        query.namespace.as_deref(),
    )?;
    let requested = query.prefix.unwrap_or_default();
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    let mut entries: Vec<ReadEntry> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut truncated = false;
    let no_tags = BTreeMap::new();

    'sources: for source in state
        .store
        .resource_list("Source", Some(&principal.namespace))?
    {
        if entries.len() >= limit {
            truncated = true;
            break;
        }
        let source_spec: SourceSpec =
            serde_json::from_value(source.spec.clone()).unwrap_or_default();
        let source_prefix = source_spec.prefix.clone().unwrap_or_default();
        if !requested.is_empty()
            && !source_prefix.starts_with(&requested)
            && !requested.starts_with(&source_prefix)
        {
            continue;
        }
        let adapter = match build_source(&source, &state.config.tls) {
            Ok(adapter) => adapter,
            Err(err) => {
                tracing::warn!(source = %source.name, error = %err, "skipping source");
                continue;
            }
        };
        // Federated key discovery is not assumed; exact-path reads still work.
        if adapter.kind() == "aquifer" {
            continue;
        }
        let list_prefix = if requested.starts_with(&source_prefix) {
            requested
                .strip_prefix(&source_prefix)
                .unwrap_or("")
                .trim_start_matches('/')
                .to_string()
        } else {
            String::new()
        };
        let keys = match adapter.list(&list_prefix).await {
            Ok(keys) => keys,
            Err(err) => {
                tracing::warn!(source = %source.name, error = %err, "source list failed");
                continue;
            }
        };
        for key in keys {
            let path = join_path(&source_prefix, &key);
            if !requested.is_empty() && !path.starts_with(&requested) {
                continue;
            }
            if !seen.insert(path.clone()) {
                continue;
            }
            if entries.len() >= limit {
                truncated = true;
                break 'sources;
            }
            entries.push(
                read_entry(
                    &state,
                    &auth,
                    &principal,
                    &path,
                    addr.ip(),
                    Some("bundle"),
                    &no_tags,
                    "http",
                )
                .await,
            );
        }
    }

    audit(
        &state,
        &auth,
        "bundle",
        Some(&requested),
        "allow",
        None,
        None,
        json!({"entries": entries.len(), "truncated": truncated, "consumer": principal.name}),
    )?;

    Ok(Json(json!({
        "consumer": principal.name,
        "namespace": principal.namespace,
        "prefix": requested,
        "entries": entries,
        "truncated": truncated,
    })))
}

pub fn join_path(prefix: &str, key: &str) -> String {
    let prefix = prefix.trim_matches('/');
    let key = key.trim_matches('/');
    match (prefix.is_empty(), key.is_empty()) {
        (true, _) => key.to_string(),
        (_, true) => prefix.to_string(),
        _ => format!("{prefix}/{key}"),
    }
}

pub fn principal_for_request(
    state: &AppState,
    auth: &AuthContext,
    consumer: Option<&str>,
    namespace: Option<&str>,
) -> AppResult<Principal> {
    match consumer {
        Some(name) => {
            require_admin(auth)?;
            let namespace = namespace.unwrap_or(&auth.namespace);
            principal_for_consumer(&state.store, namespace, name)
        }
        None => Ok(principal_from_auth(auth)),
    }
}

pub fn resolve_target(state: &AppState, namespace: &str, path: &str) -> AppResult<Resolved> {
    if let Some(item) = state.store.resource_get("Item", namespace, path)? {
        let spec: ItemSpec = serde_json::from_value(item.spec.clone())
            .map_err(|err| AppError::BadRequest(format!("invalid Item spec: {err}")))?;
        let source = state
            .store
            .resource_get("Source", namespace, &spec.source)?
            .ok_or_else(|| AppError::NotFound(format!("source '{}'", spec.source)))?;
        return Ok(Resolved {
            source,
            key: spec.key,
            sensitive: spec.sensitive,
            protocols: spec.protocols,
        });
    }

    let mut best: Option<(Resource, usize, String)> = None;
    for source in state.store.resource_list("Source", Some(namespace))? {
        let spec: SourceSpec = serde_json::from_value(source.spec.clone()).unwrap_or_default();
        let prefix = spec.prefix.clone().unwrap_or_default();
        let matches =
            prefix.is_empty() || path == prefix || path.starts_with(&format!("{prefix}/"));
        if !matches {
            continue;
        }
        let key = if prefix.is_empty() {
            path.to_string()
        } else {
            path.strip_prefix(&prefix)
                .unwrap_or(path)
                .trim_start_matches('/')
                .to_string()
        };
        if key.is_empty() {
            continue;
        }
        if best
            .as_ref()
            .map(|(_, len, _)| prefix.len() > *len)
            .unwrap_or(true)
        {
            best = Some((source, prefix.len(), key));
        }
    }
    best.map(|(source, _, key)| Resolved {
        source,
        key,
        sensitive: true,
        protocols: Vec::new(),
    })
    .ok_or_else(|| AppError::NotFound(format!("no source serves '{path}'")))
}

/// Why the resolved source/item cannot be delivered over `protocol`, if so.
pub fn protocol_denial(state: &AppState, resolved: &Resolved, protocol: &str) -> Option<String> {
    let global = &state.config.protocols.enabled;
    let source_spec: SourceSpec =
        serde_json::from_value(resolved.source.spec.clone()).unwrap_or_default();
    if !crate::protocols::allowed(global, &source_spec.protocols, protocol) {
        return Some(format!(
            "source '{}' does not allow protocol '{protocol}'",
            resolved.source.name
        ));
    }
    if !crate::protocols::allowed(global, &resolved.protocols, protocol) {
        return Some(format!("item does not allow protocol '{protocol}'"));
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub fn decide(
    state: &AppState,
    principal: &Principal,
    path: &str,
    source: &str,
    sensitive: bool,
    action: &str,
    ip: IpAddr,
    protocol: &str,
) -> AppResult<Decision> {
    authorize(
        &state.store,
        &AccessRequest {
            principal: principal.clone(),
            action: action.into(),
            resource: ResourceRef {
                path: path.into(),
                namespace: principal.namespace.clone(),
                source: Some(source.into()),
                sensitive,
            },
            context: Context {
                source_ip: Some(ip),
                time: Some(chrono::Utc::now()),
                protocol: Some(protocol.to_string()),
                ..Default::default()
            },
        },
    )
}

pub async fn read_value(
    state: &AppState,
    resolved: &Resolved,
) -> Result<crate::sources::SecretValue, crate::sources::SourceError> {
    let adapter: Box<dyn SourceAdapter> = build_source(&resolved.source, &state.config.tls)?;
    adapter.read(&resolved.key).await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn read_entry(
    state: &AppState,
    auth: &AuthContext,
    principal: &Principal,
    path: &str,
    ip: IpAddr,
    reason: Option<&str>,
    tags: &BTreeMap<String, String>,
    protocol: &str,
) -> ReadEntry {
    let mut entry = ReadEntry {
        path: path.to_string(),
        value: None,
        sensitive: true,
        source: None,
        version: None,
        allowed: false,
        reason: "not resolved".into(),
    };
    let resolved = match resolve_target(state, &principal.namespace, path) {
        Ok(resolved) => resolved,
        Err(err) => {
            entry.reason = err.to_string();
            return entry;
        }
    };
    entry.source = Some(resolved.source.name.clone());
    entry.sensitive = resolved.sensitive;
    if let Some(reason) = protocol_denial(state, &resolved, protocol) {
        entry.reason = reason;
        return entry;
    }

    let decision = match decide(
        state,
        principal,
        path,
        &resolved.source.name,
        resolved.sensitive,
        "read",
        ip,
        protocol,
    ) {
        Ok(decision) => decision,
        Err(err) => {
            entry.reason = err.to_string();
            return entry;
        }
    };
    let _ = audit(
        state,
        auth,
        "read",
        Some(path),
        if decision.allowed { "allow" } else { "deny" },
        Some(&decision.reason),
        Some(&resolved.source.name),
        json!({"reason": reason, "matched": decision.matched, "tags": tags}),
    );
    if !decision.allowed {
        entry.reason = decision.reason;
        return entry;
    }

    match read_value(state, &resolved).await {
        Ok(secret) => {
            entry.allowed = true;
            entry.reason = "ok".into();
            entry.version = secret.version.clone();
            entry.value = Some(secret.expose().to_string());
        }
        Err(err) => {
            entry.allowed = true;
            entry.reason = err.to_string();
        }
    }
    entry
}
