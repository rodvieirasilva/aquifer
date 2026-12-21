//! Authentication middleware and principal construction.

use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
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
    let token = bearer_token(&request)
        .ok_or_else(|| AppError::Unauthorized("missing bearer token".into()))?;
    let context = authenticate(&state, &token)?;
    request.extensions_mut().insert(context);
    Ok(next.run(request).await)
}

/// The token from `Authorization`, or, only for the WebSocket route, from
/// `Sec-WebSocket-Protocol: bearer.<token>`. The query string is never read.
fn bearer_token(request: &Request) -> Option<String> {
    if let Some(token) = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
    {
        return Some(token.to_string());
    }
    if is_ws_path(request) {
        return ws_protocol_token(request.headers());
    }
    None
}

fn is_ws_path(request: &Request) -> bool {
    if let Some(uri) = request.extensions().get::<axum::extract::OriginalUri>() {
        return uri.path().ends_with("/v1/ws");
    }
    let path = request.uri().path();
    // Nested routers may strip `/v1` before the middleware sees the request.
    path.ends_with("/v1/ws") || path == "/ws"
}

/// Find `bearer.<token>` in a comma-separated `Sec-WebSocket-Protocol` list.
pub fn ws_protocol_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::SEC_WEBSOCKET_PROTOCOL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .find_map(|protocol| protocol.strip_prefix("bearer."))
        .map(str::to_string)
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
        protocols: spec.protocols,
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

/// Enforce the protocol matrix for an authenticated caller.
pub fn require_protocol(state: &AppState, auth: &AuthContext, protocol: &str) -> AppResult<()> {
    let global = &state.config.protocols.enabled;
    if crate::protocols::allowed(global, &auth.protocols, protocol) {
        return Ok(());
    }
    let detail = if !global.iter().any(|p| p == protocol) {
        format!("protocol '{protocol}' is disabled on this instance")
    } else {
        format!(
            "consumer '{}' is not allowed to use protocol '{protocol}'",
            auth.consumer
        )
    };
    Err(AppError::Forbidden(detail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn ws_subprotocol_token_parsing() {
        let mut headers = HeaderMap::new();
        assert_eq!(ws_protocol_token(&headers), None);
        headers.insert(
            header::SEC_WEBSOCKET_PROTOCOL,
            HeaderValue::from_static("aquifer.v1, bearer.aq_abcd_secret"),
        );
        assert_eq!(
            ws_protocol_token(&headers).as_deref(),
            Some("aq_abcd_secret")
        );
        headers.insert(
            header::SEC_WEBSOCKET_PROTOCOL,
            HeaderValue::from_static("aquifer.v1"),
        );
        assert_eq!(ws_protocol_token(&headers), None);
    }

    #[test]
    fn ws_tokens_are_only_read_for_the_ws_route() {
        let request = |uri: &str| {
            Request::builder()
                .uri(uri)
                .header(
                    header::SEC_WEBSOCKET_PROTOCOL,
                    "aquifer.v1, bearer.aq_abcd_secret",
                )
                .body(axum::body::Body::empty())
                .unwrap()
        };
        // Nested routers may see `/ws`; direct calls see `/v1/ws`.
        assert_eq!(
            bearer_token(&request("/ws")).as_deref(),
            Some("aq_abcd_secret")
        );
        assert_eq!(
            bearer_token(&request("/v1/ws")).as_deref(),
            Some("aq_abcd_secret")
        );
        assert_eq!(bearer_token(&request("/v1/read")), None);
    }
}
