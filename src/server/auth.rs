//! Authentication middleware and principal construction.

use axum::extract::{Request, State};
use axum::http::header;
use axum::middleware::Next;
use axum::response::Response;
use chrono::{DateTime, Utc};
use subtle::ConstantTimeEq;

use super::state::AppState;
use crate::auth::{AuthContext, hash_token, token_prefix};
use crate::domain::manifest::ConsumerSpec;
use crate::error::{AppError, AppResult};
use crate::policy::Principal;
use crate::store::{Credential, Store};

pub async fn require_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Unauthorized("missing bearer token".into()))?;
    let context = authenticate(&state, token)?;
    request.extensions_mut().insert(context);
    Ok(next.run(request).await)
}

pub fn authenticate(state: &AppState, token: &str) -> AppResult<AuthContext> {
    let prefix =
        token_prefix(token).ok_or_else(|| AppError::Unauthorized("invalid token format".into()))?;
    let (credential, stored_hash) = state
        .store
        .credential_find(prefix)?
        .ok_or_else(|| AppError::Unauthorized("unknown token".into()))?;
    if credential.revoked_at.is_some() {
        return Err(AppError::Unauthorized("token revoked".into()));
    }
    if let Some(expires_at) = &credential.expires_at
        && let Ok(expiry) = expires_at.parse::<DateTime<Utc>>()
        && expiry < Utc::now()
    {
        return Err(AppError::Unauthorized("token expired".into()));
    }
    let expected = hash_token(token);
    if !bool::from(expected.as_bytes().ct_eq(stored_hash.as_bytes())) {
        return Err(AppError::Unauthorized("invalid token".into()));
    }
    context_for_credential(&state.store, &credential)
}

pub fn context_for_credential(store: &Store, credential: &Credential) -> AppResult<AuthContext> {
    let resource = store
        .resource_get("Consumer", &credential.namespace, &credential.consumer)?
        .ok_or_else(|| {
            AppError::Unauthorized(format!(
                "consumer '{}' no longer exists",
                credential.consumer
            ))
        })?;
    let spec: ConsumerSpec = serde_json::from_value(resource.spec).unwrap_or_default();
    if spec.disabled {
        return Err(AppError::Unauthorized("consumer disabled".into()));
    }
    Ok(AuthContext {
        consumer: credential.consumer.clone(),
        kind: spec.kind,
        namespace: credential.namespace.clone(),
        roles: spec.roles,
        attributes: spec.attributes,
        scopes: credential.scopes.clone(),
        credential_id: credential.id.clone(),
    })
}

pub fn principal_from_auth(auth: &AuthContext) -> Principal {
    Principal {
        id: format!("{}/Consumer/{}", auth.namespace, auth.consumer),
        name: auth.consumer.clone(),
        kind: auth.kind.clone(),
        namespace: auth.namespace.clone(),
        roles: auth.roles.clone(),
        attributes: auth.attributes.clone(),
    }
}

pub fn principal_for_consumer(store: &Store, namespace: &str, name: &str) -> AppResult<Principal> {
    let resource = store
        .resource_get("Consumer", namespace, name)?
        .ok_or_else(|| AppError::NotFound(format!("consumer {namespace}/{name}")))?;
    let spec: ConsumerSpec = serde_json::from_value(resource.spec).unwrap_or_default();
    Ok(Principal {
        id: format!("{namespace}/Consumer/{name}"),
        name: name.to_string(),
        kind: spec.kind,
        namespace: namespace.to_string(),
        roles: spec.roles,
        attributes: spec.attributes,
    })
}

pub fn require_admin(auth: &AuthContext) -> AppResult<()> {
    if auth.is_admin() {
        Ok(())
    } else {
        Err(AppError::Forbidden("admin scope required".into()))
    }
}

pub fn require_manage(auth: &AuthContext) -> AppResult<()> {
    if auth.can_manage() {
        Ok(())
    } else {
        Err(AppError::Forbidden("write scope required".into()))
    }
}
