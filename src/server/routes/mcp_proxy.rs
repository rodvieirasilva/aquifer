//! Policy-enforcing gateway in front of an upstream MCP server.
//!
//! `POST /v1/mcp/proxy/{name}` loads an `McpUpstream` resource from the
//! caller's namespace, optionally restricts the operation to `spec.tools`,
//! asks the normal policy engine about `mcp/{name}/{operation}` with action
//! `mcp.call`, audits the decision, and only then forwards the JSON-RPC body.

use std::net::SocketAddr;
use std::time::Duration;

use axum::extract::{ConnectInfo, Path, State};
use axum::http::HeaderMap;
use axum::{Extension, Json};
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::domain::manifest::McpUpstreamSpec;
use crate::error::{AppError, AppResult};
use crate::server::auth::{principal_from_auth, require_protocol};
use crate::server::routes::audit;
use crate::server::routes::data::decide;
use crate::server::state::AppState;
use crate::sources::resolve_credential;

const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(15);

pub async fn proxy(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Path(name): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> AppResult<Json<Value>> {
    require_protocol(&state, &auth, "mcp-http")?;
    let resource = state
        .store
        .resource_get("McpUpstream", &auth.namespace, &name)?
        .ok_or_else(|| AppError::NotFound(format!("mcp upstream {name}")))?;
    let spec: McpUpstreamSpec = serde_json::from_value(resource.spec.clone())
        .map_err(|err| AppError::BadRequest(format!("invalid McpUpstream spec: {err}")))?;
    if !spec.enabled {
        return Err(AppError::NotFound(format!("mcp upstream {name}")));
    }

    let method = body.get("method").and_then(Value::as_str).unwrap_or("");
    let operation = if method == "tools/call" {
        body.pointer("/params/name")
            .and_then(Value::as_str)
            .unwrap_or("")
    } else {
        method
    };
    if operation.is_empty() {
        return Err(AppError::BadRequest(
            "JSON-RPC request has no method or tool name".into(),
        ));
    }

    let trace_id = headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let resource_path = format!("mcp/{name}/{operation}");

    // The per-upstream allowlist is a hard gate before policy.
    if !spec.tools.is_empty() && !spec.tools.iter().any(|tool| tool == operation) {
        audit(
            &state,
            &auth,
            "mcp.proxy",
            Some(&resource_path),
            "deny",
            Some("operation not in McpUpstream.spec.tools"),
            Some(&name),
            json!({"trace_id": trace_id, "operation": operation, "method": method}),
        )?;
        return Err(AppError::Forbidden(format!(
            "operation '{operation}' is not allowed on mcp upstream '{name}'"
        )));
    }

    let principal = principal_from_auth(&auth);
    let decision = decide(
        &state,
        &principal,
        &resource_path,
        &name,
        false,
        "mcp.call",
        addr.ip(),
        "mcp-http",
    )?;
    audit(
        &state,
        &auth,
        "mcp.proxy",
        Some(&resource_path),
        if decision.allowed { "allow" } else { "deny" },
        Some(&decision.reason),
        Some(&name),
        json!({
            "trace_id": trace_id,
            "operation": operation,
            "method": method,
            "matched": decision.matched,
        }),
    )?;
    if !decision.allowed {
        return Err(AppError::Forbidden(decision.reason));
    }

    forward(&spec, body).await
}

/// Send the JSON-RPC body upstream and return its JSON response.
async fn forward(spec: &McpUpstreamSpec, body: Value) -> AppResult<Json<Value>> {
    let client = reqwest::Client::builder()
        .timeout(UPSTREAM_TIMEOUT)
        .build()
        .map_err(|err| AppError::Internal(format!("http client: {err}")))?;
    let mut request = client.post(&spec.url).json(&body);
    if let Some(reference) = spec.credential_ref.as_deref() {
        let token = resolve_credential(reference)
            .map_err(|err| AppError::Unavailable(format!("credential: {err}")))?;
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|err| AppError::Unavailable(format!("upstream request failed: {err}")))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|err| AppError::Unavailable(format!("upstream response: {err}")))?;
    if !status.is_success() {
        return Err(AppError::Unavailable(format!(
            "upstream returned HTTP {status}"
        )));
    }
    let value: Value = serde_json::from_str(&text)
        .map_err(|err| AppError::Unavailable(format!("upstream returned invalid JSON: {err}")))?;
    Ok(Json(value))
}
