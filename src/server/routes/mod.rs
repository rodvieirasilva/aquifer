//! Route table and shared handler helpers.

pub mod audit;
pub mod data;
pub mod decisions;
pub mod events;
pub mod federation;
pub mod friendly;
pub mod mcp_proxy;
pub mod openapi;
pub mod ops;
pub mod resource_service;
pub mod resources;
pub mod schema_routes;
pub mod source_admin;
pub mod ws;

use axum::Router;
use axum::middleware;
use axum::routing::{delete, get, post};
use serde_json::Value;

use super::auth::{require_auth, require_protocol};
use super::state::AppState;
use crate::auth::AuthContext;
use crate::error::AppResult;
use crate::policy::{AccessRequest, Context, ResourceRef, authorize};
use crate::store::AuditEntry;

pub fn router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/auth/whoami", get(auth_routes::whoami))
        .route("/auth/token", post(auth_routes::create_token))
        .route("/auth/tokens", get(auth_routes::list_tokens))
        .route("/auth/tokens/{prefix}", delete(auth_routes::revoke_token))
        .route(
            "/resources/{kind}",
            get(resources::list).post(resources::upsert),
        )
        .route(
            "/resources/{kind}/one",
            get(resources::get).delete(resources::delete),
        )
        .route("/schema", get(schema_routes::manifest))
        .route("/schema/{kind}", get(schema_routes::spec))
        .merge(friendly::router())
        .route("/sources/{name}/health", get(source_admin::health))
        .route("/sources/{name}/test", post(source_admin::test))
        .route("/apply", post(resources::apply))
        .route("/plan", post(resources::plan))
        .route("/export", get(resources::export))
        .route("/validate", post(resources::validate))
        .route("/namespaces", get(resources::namespaces))
        .route("/read", post(data::read))
        .route("/bundle", get(data::bundle))
        .route("/policy/check", post(decisions::policy_check))
        .route("/policy/test", post(decisions::policy_test))
        .route("/policy/explain", post(decisions::policy_check))
        .route("/flags/evaluate", post(decisions::flag_evaluate))
        .route("/events", get(events::stream))
        .route("/ws", get(ws::handler))
        .route("/audit", get(audit::list))
        .route("/federation/read", post(federation::read))
        .route("/mcp", post(mcp_http))
        .route("/mcp/proxy/{name}", post(mcp_proxy::proxy))
        .layer(middleware::from_fn_with_state(state.clone(), require_auth));

    let root: Router<AppState> = Router::new()
        .route("/healthz", get(ops::healthz))
        .route("/readyz", get(ops::readyz))
        .route("/version", get(ops::version))
        .route("/metrics", get(ops::metrics))
        .route("/openapi.json", get(openapi::spec))
        .route("/docs", get(openapi::docs))
        .route("/.well-known/aquifer.json", get(ops::well_known))
        .nest("/v1", protected)
        .layer(tower_http::trace::TraceLayer::new_for_http());

    root.fallback(web_fallback).with_state(state)
}

pub mod auth_routes;

/// Static WebUI with SPA fallback, or a friendly page when it is not built.
async fn web_fallback(
    axum::extract::State(state): axum::extract::State<AppState>,
    uri: axum::http::Uri,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if uri.path().starts_with("/v1/") {
        return crate::error::AppError::NotFound(uri.path().to_string()).into_response();
    }
    let dir = &state.config.server.web_dir;
    let index = dir.join("index.html");
    if index.exists() {
        let relative = uri.path().trim_start_matches('/');
        let candidate = dir.join(relative);
        if !relative.is_empty()
            && candidate.is_file()
            && let Ok(bytes) = tokio::fs::read(&candidate).await
        {
            let mime = mime_for(&candidate);
            return ([(axum::http::header::CONTENT_TYPE, mime)], bytes).into_response();
        }
        if let Ok(bytes) = tokio::fs::read(&index).await {
            return (
                [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
                bytes,
            )
                .into_response();
        }
    }
    axum::response::Html(
        "<!doctype html><html><head><title>Aquifer</title></head><body style=\"font-family:sans-serif;max-width:40rem;margin:4rem auto\"><h1>Aquifer</h1><p>The API is running, but the Web UI has not been built yet.</p><p>Run <code>npm --prefix web run build</code>, or use the CLI.</p><p><a href=\"/healthz\">health</a> · <a href=\"/version\">version</a> · <a href=\"/v1/export\">export (auth required)</a></p></body></html>",
    )
    .into_response()
}

fn mime_for(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "json" => "application/json",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Append an audit record with the caller as actor.
#[allow(clippy::too_many_arguments)]
pub fn audit(
    state: &AppState,
    auth: &AuthContext,
    action: &str,
    resource: Option<&str>,
    decision: &str,
    reason: Option<&str>,
    source: Option<&str>,
    details: Value,
) -> AppResult<()> {
    state.store.audit_append(&AuditEntry {
        actor: auth.consumer.clone(),
        consumer: Some(auth.consumer.clone()),
        action: action.into(),
        resource: resource.map(str::to_string),
        decision: decision.into(),
        reason: reason.map(str::to_string),
        source: source.map(str::to_string),
        ip: None,
        request_id: None,
        trace_id: details
            .get("trace_id")
            .and_then(Value::as_str)
            .map(str::to_string),
        details,
    })?;
    Ok(())
}

pub fn publish_resource_event(
    state: &AppState,
    kind: &str,
    namespace: &str,
    name: &str,
    deleted: bool,
) {
    let event_kind = match (kind, deleted) {
        ("Item", true) => "item.deleted",
        ("Flag", _) => "flag.changed",
        ("Policy" | "Grant", _) => "policy.changed",
        ("Source", _) => "source.changed",
        ("FederationPeer", _) => "federation.peer.changed",
        (_, true) => "resource.deleted",
        _ => "item.changed",
    };
    let path = matches!(kind, "Item").then(|| name.to_string());
    state.events.publish(event_kind, namespace, path, None);
}

/// Whether `auth` may see `event` over `protocol`, using the read policy.
pub fn event_visible(
    state: &AppState,
    auth: &AuthContext,
    protocol: &str,
    event: &super::events::Event,
) -> bool {
    if auth.is_admin() {
        return true;
    }
    let Some(path) = &event.path else {
        // Metadata-only events carry no secret path.
        return true;
    };
    authorize(
        &state.store,
        &AccessRequest {
            principal: super::auth::principal_from_auth(auth),
            action: "read".into(),
            resource: ResourceRef {
                path: path.clone(),
                namespace: event.namespace.clone(),
                source: event.source.clone(),
                sensitive: true,
            },
            context: Context {
                protocol: Some(protocol.to_string()),
                ..Default::default()
            },
        },
    )
    .map(|decision| decision.allowed)
    .unwrap_or(false)
}

async fn mcp_http(
    axum::extract::State(state): axum::extract::State<AppState>,
    axum::Extension(auth): axum::Extension<crate::auth::AuthContext>,
    axum::Json(request): axum::Json<Value>,
) -> AppResult<axum::Json<Value>> {
    require_protocol(&state, &auth, "mcp-http")?;
    match crate::mcp::handle_http(&state, &auth, request).await {
        Some(response) => Ok(axum::Json(response)),
        None => Ok(axum::Json(
            serde_json::json!({"jsonrpc": "2.0", "id": null, "result": {}}),
        )),
    }
}
