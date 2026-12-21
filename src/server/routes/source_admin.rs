//! Source health and connection tests.

use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::error::{AppError, AppResult};
use crate::server::auth::require_admin;
use crate::server::routes::audit;
use crate::server::state::AppState;
use crate::sources::build;

#[derive(Debug, Deserialize, Default)]
pub struct NamespaceQuery {
    pub namespace: Option<String>,
}

pub async fn health(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(name): Path<String>,
    Query(query): Query<NamespaceQuery>,
) -> AppResult<Json<Value>> {
    probe(&state, &auth, &name, query.namespace.as_deref(), false).await
}

pub async fn test(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(name): Path<String>,
    Query(query): Query<NamespaceQuery>,
) -> AppResult<Json<Value>> {
    probe(&state, &auth, &name, query.namespace.as_deref(), true).await
}

async fn probe(
    state: &AppState,
    auth: &AuthContext,
    name: &str,
    namespace: Option<&str>,
    list_keys: bool,
) -> AppResult<Json<Value>> {
    require_admin(auth)?;
    let namespace = namespace.unwrap_or(&auth.namespace);
    let source = state
        .store
        .resource_get("Source", namespace, name)?
        .ok_or_else(|| AppError::NotFound(format!("source {namespace}/{name}")))?;
    let adapter =
        build(&source, &state.config.tls).map_err(|err| AppError::BadRequest(err.to_string()))?;
    let health = adapter.probe().await;
    let keys = if list_keys {
        adapter.list("").await.map(|keys| keys.len()).ok()
    } else {
        None
    };
    audit(
        state,
        auth,
        "source.test",
        Some(name),
        "allow",
        None,
        Some(name),
        json!({"status": health.status, "keys": keys}),
    )?;
    Ok(Json(json!({
        "source": name,
        "namespace": namespace,
        "status": health.status,
        "message": health.message,
        "keys": keys,
    })))
}
