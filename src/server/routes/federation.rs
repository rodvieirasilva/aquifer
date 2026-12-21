//! Inbound federation: a peer reads through this instance.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, State};
use axum::http::HeaderMap;
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::auth::AuthContext;
use crate::domain::manifest::FederationPeerSpec;
use crate::error::{AppError, AppResult};
use crate::policy::path_allows;
use crate::server::auth::{principal_from_auth, require_protocol};
use crate::server::routes::audit;
use crate::server::routes::data::{decide, protocol_denial, read_value, resolve_target};
use crate::server::state::AppState;

#[derive(Debug, Deserialize)]
pub struct FederationReadRequest {
    pub paths: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct FederationEntry {
    pub path: String,
    pub allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub sensitive: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub reason: String,
}

pub async fn read(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<FederationReadRequest>,
) -> AppResult<Json<Value>> {
    require_protocol(&state, &auth, "federation")?;
    if !auth.is_peer() {
        return Err(AppError::Forbidden("peer credential required".into()));
    }
    let peer_name = auth
        .peer_name()
        .ok_or_else(|| AppError::Forbidden("peer scope required".into()))?
        .to_string();
    let peer = state
        .store
        .resource_get("FederationPeer", &auth.namespace, &peer_name)?
        .ok_or_else(|| AppError::Forbidden(format!("peer '{peer_name}' is not configured")))?;
    let peer_spec: FederationPeerSpec =
        serde_json::from_value(peer.spec.clone()).unwrap_or_default();
    let hop = headers
        .get("x-aquifer-hop")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    if hop > 2 {
        return Err(AppError::BadRequest("federation hop limit exceeded".into()));
    }
    let trace_id = headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let principal = principal_from_auth(&auth);
    let mut entries = Vec::new();
    for path in body.paths.iter().take(100) {
        let mut entry = FederationEntry {
            path: path.clone(),
            allowed: false,
            value: None,
            sensitive: true,
            version: None,
            reason: "denied".into(),
        };
        if !peer_spec
            .paths
            .iter()
            .any(|allowed| path_allows(allowed, path))
        {
            entry.reason = "path not delegated to this peer".into();
            audit(
                &state,
                &auth,
                "federation.read",
                Some(path),
                "deny",
                Some(&entry.reason),
                None,
                json!({"peer": peer_name, "trace_id": trace_id, "hop": hop}),
            )?;
            entries.push(entry);
            continue;
        }
        let resolved = match resolve_target(&state, &principal.namespace, path) {
            Ok(resolved) => resolved,
            Err(err) => {
                entry.reason = err.to_string();
                entries.push(entry);
                continue;
            }
        };
        entry.sensitive = resolved.sensitive;
        if let Some(reason) = protocol_denial(&state, &resolved, "federation") {
            entry.reason = reason;
            entries.push(entry);
            continue;
        }
        let decision = decide(
            &state,
            &principal,
            path,
            &resolved.source.name,
            resolved.sensitive,
            "read",
            addr.ip(),
            "federation",
        )?;
        audit(
            &state,
            &auth,
            "federation.read",
            Some(path),
            if decision.allowed { "allow" } else { "deny" },
            Some(&decision.reason),
            Some(&resolved.source.name),
            json!({"peer": peer_name, "trace_id": trace_id, "hop": hop}),
        )?;
        if !decision.allowed {
            entry.reason = decision.reason;
            entries.push(entry);
            continue;
        }
        match read_value(&state, &resolved).await {
            Ok(secret) => {
                entry.allowed = true;
                entry.reason = "ok".into();
                entry.version = secret.version.clone();
                entry.value = Some(secret.expose().to_string());
            }
            Err(err) => entry.reason = err.to_string(),
        }
        entries.push(entry);
    }

    Ok(Json(json!({
        "peer": peer_name,
        "trace_id": trace_id,
        "entries": entries,
    })))
}
