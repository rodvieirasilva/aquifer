//! MCP token tools: list, create and revoke credentials for a consumer.
//!
//! Same stores and the same audit actions as `/v1/auth/tokens`; the plaintext
//! token is returned once by `create_token` and never stored or listed.

use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::error::{AppError, AppResult};
use crate::policy::Principal;
use crate::server::auth::principal_for_consumer;
use crate::server::routes::audit;
use crate::server::state::AppState;

const TOOLS: &[&str] = &["list_tokens", "create_token", "revoke_token"];

pub fn is_tool(name: &str) -> bool {
    TOOLS.contains(&name)
}

pub fn definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "list_tokens",
            "title": "List tokens",
            "description": "List credential metadata (prefix, last4, scopes, expiry) for a consumer. Admin only. Never returns a token.",
            "inputSchema": {"type": "object", "properties": {
                "consumer": {"type": "string", "description": "Consumer name; defaults to the caller."},
                "namespace": {"type": "string", "default": "default"}
            }, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true}
        }),
        json!({
            "name": "create_token",
            "title": "Create a token",
            "description": "Issue a scoped token for a consumer. Admin only, audited. The token is shown once.",
            "inputSchema": {"type": "object", "properties": {
                "consumer": {"type": "string"},
                "namespace": {"type": "string", "default": "default"},
                "kind": {"type": "string", "default": "pat"},
                "scopes": {"type": "array", "items": {"type": "string"}},
                "ttl": {"type": "string", "description": "Duration such as 24h or 30d; omitted means no expiry."}
            }, "required": ["consumer"], "additionalProperties": false},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false}
        }),
        json!({
            "name": "revoke_token",
            "title": "Revoke a token",
            "description": "Revoke a credential by prefix. Admin only, audited, hot-reloaded.",
            "inputSchema": {"type": "object", "properties": {
                "prefix": {"type": "string"}
            }, "required": ["prefix"], "additionalProperties": false},
            "annotations": {"readOnlyHint": false, "destructiveHint": true, "idempotentHint": true}
        }),
    ]
}

pub async fn call(
    state: &AppState,
    principal: &Principal,
    name: &str,
    args: Value,
) -> AppResult<Value> {
    require_admin(principal)?;
    match name {
        "list_tokens" => {
            let consumer = args
                .get("consumer")
                .and_then(Value::as_str)
                .unwrap_or(&principal.name);
            let credentials = state.store.credential_list(Some(consumer))?;
            Ok(json!({
                "tokens": credentials.iter().map(|c| c.public()).collect::<Vec<_>>()
            }))
        }
        "create_token" => {
            let consumer = required_str(&args, "consumer")?;
            let namespace = args
                .get("namespace")
                .and_then(Value::as_str)
                .unwrap_or(&principal.namespace);
            // The consumer must exist; this also validates the namespace.
            principal_for_consumer(&state.store, namespace, consumer)?;
            let kind = args.get("kind").and_then(Value::as_str).unwrap_or("pat");
            let scopes: Vec<String> = args
                .get("scopes")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let scopes = if scopes.is_empty() {
                vec!["read".to_string()]
            } else {
                scopes
            };
            if scopes.iter().any(|scope| scope == "admin") {
                require_admin(principal)?;
            }
            let ttl = match args.get("ttl").and_then(Value::as_str) {
                Some(raw) => Some(
                    crate::config::parse_duration(raw)
                        .ok_or_else(|| AppError::BadRequest("invalid ttl".into()))?,
                ),
                None => None,
            };
            let issued =
                crate::auth::issue_token(&state.store, consumer, namespace, kind, &scopes, ttl)?;
            let auth = auth_from(principal);
            audit(
                state,
                &auth,
                "token.create",
                Some(&format!("{namespace}/Consumer/{consumer}")),
                "allow",
                None,
                None,
                json!({"prefix": issued.credential.prefix, "scopes": scopes}),
            )?;
            Ok(json!({
                "token": issued.token,
                "credential": issued.credential.public(),
                "warning": "the token is shown once and cannot be retrieved again"
            }))
        }
        "revoke_token" => {
            let prefix = required_str(&args, "prefix")?;
            let (credential, _) = state
                .store
                .credential_find(prefix)?
                .ok_or_else(|| AppError::NotFound(format!("token {prefix}")))?;
            let revoked = state.store.credential_revoke(prefix)?;
            let auth = auth_from(principal);
            audit(
                state,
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
            Ok(json!({"revoked": revoked}))
        }
        other => Err(AppError::BadRequest(format!("unknown tool '{other}'"))),
    }
}

fn require_admin(principal: &Principal) -> AppResult<()> {
    if principal.roles.iter().any(|role| role == "admin") {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "admin role required for MCP token tools".into(),
        ))
    }
}

fn required_str<'a>(args: &'a Value, key: &str) -> AppResult<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest(format!("missing required argument '{key}'")))
}

fn auth_from(principal: &Principal) -> AuthContext {
    AuthContext {
        consumer: principal.name.clone(),
        kind: principal.kind.clone(),
        namespace: principal.namespace.clone(),
        roles: principal.roles.clone(),
        attributes: principal.attributes.clone(),
        scopes: Vec::new(),
        credential_id: "mcp".into(),
        protocols: Vec::new(),
    }
}
