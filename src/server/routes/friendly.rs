//! Friendly REST aliases: `/v1/sources`, `/v1/flags`, `/v1/federation/peers`...
//!
//! Every handler delegates to `resource_service`, the same code behind
//! `/v1/resources/{kind}`, so validation, admin gating and auditing are shared.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Extension, Json, Router};
use serde::Deserialize;
use serde_json::Value;

use crate::auth::AuthContext;
use crate::domain::manifest::ResourceKind;
use crate::error::AppResult;
use crate::server::routes::resource_service;
use crate::server::state::AppState;
use crate::store::Resource;

/// Segment -> kind. The router and the OpenAPI test both read this table.
pub const RESOURCES: &[(&str, ResourceKind)] = &[
    ("sources", ResourceKind::Source),
    ("consumers", ResourceKind::Consumer),
    ("flags", ResourceKind::Flag),
    ("grants", ResourceKind::Grant),
    ("policies", ResourceKind::Policy),
    ("items", ResourceKind::Item),
    ("webhooks", ResourceKind::Webhook),
    ("retention", ResourceKind::Retention),
    ("schemas", ResourceKind::Schema),
    ("mcp-upstreams", ResourceKind::McpUpstream),
    ("federation/peers", ResourceKind::FederationPeer),
];

#[derive(Clone)]
struct Kind(&'static str);

#[derive(Debug, Deserialize, Default)]
struct NamespaceQuery {
    namespace: Option<String>,
}

pub fn router() -> Router<AppState> {
    let mut router = Router::new();
    for (segment, kind) in RESOURCES {
        router = router.merge(for_kind(segment, kind.as_str()));
    }
    router
}

fn for_kind(segment: &str, kind: &'static str) -> Router<AppState> {
    Router::new()
        .route(&format!("/{segment}"), get(list).post(create))
        .route(
            &format!("/{segment}/{{name}}"),
            get(one).put(replace).patch(patch).delete(remove),
        )
        .layer(Extension(Kind(kind)))
}

async fn list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Extension(Kind(kind)): Extension<Kind>,
    Query(query): Query<NamespaceQuery>,
) -> AppResult<Json<Value>> {
    resource_service::list_kind(&state, &auth, kind, query.namespace.as_deref())
}

async fn one(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Extension(Kind(kind)): Extension<Kind>,
    Path(name): Path<String>,
    Query(query): Query<NamespaceQuery>,
) -> AppResult<Json<Resource>> {
    let namespace = query.namespace.unwrap_or_else(|| "default".into());
    resource_service::get_kind(&state, &auth, kind, &namespace, &name)
}

async fn create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Extension(Kind(kind)): Extension<Kind>,
    Json(body): Json<Value>,
) -> AppResult<Json<Resource>> {
    resource_service::create_kind(&state, &auth, kind, body)
}

async fn replace(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Extension(Kind(kind)): Extension<Kind>,
    Path(name): Path<String>,
    Query(query): Query<NamespaceQuery>,
    Json(body): Json<Value>,
) -> AppResult<Json<Resource>> {
    let namespace = query.namespace.unwrap_or_else(|| "default".into());
    resource_service::replace_kind(&state, &auth, kind, &namespace, &name, body)
}

async fn patch(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Extension(Kind(kind)): Extension<Kind>,
    Path(name): Path<String>,
    Query(query): Query<NamespaceQuery>,
    Json(body): Json<Value>,
) -> AppResult<Json<Resource>> {
    let namespace = query.namespace.unwrap_or_else(|| "default".into());
    resource_service::patch_kind(&state, &auth, kind, &namespace, &name, body)
}

async fn remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Extension(Kind(kind)): Extension<Kind>,
    Path(name): Path<String>,
    Query(query): Query<NamespaceQuery>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let namespace = query.namespace.unwrap_or_else(|| "default".into());
    resource_service::delete_kind(&state, &auth, kind, &namespace, &name)
}
