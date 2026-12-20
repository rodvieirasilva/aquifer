//! Token and identity endpoints.

use axum::Extension;
use axum::Json;
use axum::extract::{Path, Query, State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::error::{AppError, AppResult};
use crate::server::auth::{principal_for_consumer, require_admin};
use crate::server::routes::audit;
use crate::server::state::AppState;

#[derive(Debug, Deserialize, Default)]
pub struct TokenQuery {
    pub consumer: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateToken {
    pub consumer: Option<String>,
    pub namespace: Option<String>,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Duration such as `24h`, `30m` or `7d`; omitted means no expiry.
    pub ttl: Option<String>,
}

fn default_kind() -> String {
    "pat".into()
}

pub async fn whoami(Extension(auth): Extension<AuthContext>) -> Json<Value> {
    Json(json!({
        "consumer": auth.consumer,
        "namespace": auth.namespace,
        "kind": auth.kind,
        "roles": auth.roles,
        "scopes": auth.scopes,
        "credential_id": auth.credential_id,
        "admin": auth.is_admin(),
        "peer": auth.is_peer(),
    }))
}

pub async fn create_token(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<CreateToken>,
) -> AppResult<Json<Value>> {
    let consumer = body
        .consumer
        .clone()
        .unwrap_or_else(|| auth.consumer.clone());
    let namespace = body
        .namespace
        .clone()
        .unwrap_or_else(|| auth.namespace.clone());
    if consumer != auth.consumer {
        require_admin(&auth)?;
    } else if !auth.can_manage() {
        return Err(AppError::Forbidden("write scope required".into()));
    }
    // The consumer must exist; this also validates the namespace.
    principal_for_consumer(&state.store, &namespace, &consumer)?;
    let scopes = if body.scopes.is_empty() {
        vec!["read".to_string()]
    } else {
        body.scopes.clone()
    };
    if scopes.iter().any(|s| s == "admin") {
        require_admin(&auth)?;
    }
    let ttl = match body.ttl.as_deref() {
        Some(raw) => Some(
            crate::config::parse_duration(raw)
                .ok_or_else(|| AppError::BadRequest("invalid ttl".into()))?,
        ),
        None => None,
    };
    let issued = crate::auth::issue_token(
        &state.store,
        &consumer,
        &namespace,
        &body.kind,
        &scopes,
        ttl,
    )?;
    audit(
        &state,
        &auth,
        "token.create",
        Some(&format!("{namespace}/Consumer/{consumer}")),
        "allow",
        None,
        None,
        json!({"prefix": issued.credential.prefix, "scopes": scopes}),
    )?;
    Ok(Json(json!({
        "token": issued.token,
        "credential": issued.credential.public(),
        "warning": "the token is shown once and cannot be retrieved again",
    })))
}

pub async fn list_tokens(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<TokenQuery>,
) -> AppResult<Json<Value>> {
    let consumer = query.consumer.unwrap_or_else(|| auth.consumer.clone());
    if consumer != auth.consumer {
        require_admin(&auth)?;
    }
    let credentials = state.store.credential_list(Some(&consumer))?;
    Ok(Json(json!({
        "tokens": credentials.iter().map(|c| c.public()).collect::<Vec<_>>()
    })))
}

pub async fn revoke_token(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(prefix): Path<String>,
) -> AppResult<Json<Value>> {
    let (credential, _) = state
        .store
        .credential_find(&prefix)?
        .ok_or_else(|| AppError::NotFound(format!("token {prefix}")))?;
    if credential.consumer != auth.consumer {
        require_admin(&auth)?;
    }
    let revoked = state.store.credential_revoke(&prefix)?;
    audit(
        &state,
        &auth,
        "token.revoke",
        Some(&format!(
            "{}/Consumer/{}",
            credential.namespace, credential.consumer
        )),
        "allow",
        None,
        None,
        json!({"prefix": prefix, "revoked": revoked}),
    )?;
    Ok(Json(json!({"revoked": revoked})))
}
