//! MCP tool definitions and dispatch. Reads go through the same policy path
//! as the HTTP API; writes are proposals, never direct mutations.

use std::net::{IpAddr, Ipv4Addr};

use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::domain::manifest::{FlagSpec, SourceSpec};
use crate::error::{AppError, AppResult};
use crate::flags::{EvalContext, evaluate};
use crate::policy::Principal;
use crate::server::routes::audit;
use crate::server::routes::data::{decide, read_entry};
use crate::server::state::AppState;

pub fn definitions() -> Vec<Value> {
    let mut tools = vec![
        json!({
            "name": "list_paths",
            "title": "List config paths",
            "description": "List item paths and source prefixes visible in a namespace.",
            "inputSchema": {"type": "object", "properties": {
                "prefix": {"type": "string", "description": "Only paths starting with this prefix."}
            }, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true}
        }),
        json!({
            "name": "read_config",
            "title": "Read config or secret",
            "description": "Read one path through Aquifer policy. The decision and read are audited.",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string"}
            }, "required": ["path"], "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true}
        }),
        json!({
            "name": "check_policy",
            "title": "Check a policy decision",
            "description": "Ask whether the current consumer may perform an action on a path.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "default": "read"},
                "path": {"type": "string"},
                "source": {"type": "string"}
            }, "required": ["path"], "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true}
        }),
        json!({
            "name": "evaluate_flag",
            "title": "Evaluate a feature flag",
            "description": "Evaluate a flag for the current consumer and its attributes.",
            "inputSchema": {"type": "object", "properties": {
                "flag": {"type": "string"}
            }, "required": ["flag"], "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true}
        }),
        json!({
            "name": "propose_change",
            "title": "Propose a change",
            "description": "Create a pending proposal for an admin to approve. Never applies the change.",
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string"},
                "resource": {"type": "string"},
                "payload": {"type": "object"}
            }, "required": ["action", "resource"], "additionalProperties": false},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false}
        }),
    ];
    tools.extend(super::resources::definitions());
    tools.extend(super::tokens::definitions());
    tools
}

pub async fn call(
    state: &AppState,
    principal: &Principal,
    protocol: &str,
    name: &str,
    args: Value,
) -> AppResult<Value> {
    if super::resources::is_tool(name) {
        return super::resources::call(state, principal, name, args).await;
    }
    if super::tokens::is_tool(name) {
        return super::tokens::call(state, principal, name, args).await;
    }
    match name {
        "list_paths" => {
            let prefix = args.get("prefix").and_then(Value::as_str).unwrap_or("");
            let mut paths = Vec::new();
            for resource in state
                .store
                .resource_list("Item", Some(&principal.namespace))?
            {
                if resource.name.starts_with(prefix) {
                    paths.push(json!({"path": resource.name, "kind": "Item"}));
                }
            }
            for resource in state
                .store
                .resource_list("Source", Some(&principal.namespace))?
            {
                let spec: SourceSpec =
                    serde_json::from_value(resource.spec.clone()).unwrap_or_default();
                let path = spec.prefix.unwrap_or_default();
                if path.starts_with(prefix) {
                    paths.push(json!({"path": path, "kind": "Source", "source": resource.name}));
                }
            }
            Ok(json!({"paths": paths}))
        }
        "read_config" => {
            let path = required_str(&args, "path")?;
            let auth = auth_from_principal(principal);
            let entry = read_entry(
                state,
                &auth,
                principal,
                path,
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                Some("mcp"),
                &std::collections::BTreeMap::new(),
                protocol,
            )
            .await;
            Ok(serde_json::to_value(entry).unwrap_or(Value::Null))
        }
        "check_policy" => {
            let path = required_str(&args, "path")?;
            let action = args.get("action").and_then(Value::as_str).unwrap_or("read");
            let source = args.get("source").and_then(Value::as_str).unwrap_or("mcp");
            let decision = decide(
                state,
                principal,
                path,
                source,
                true,
                action,
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                protocol,
            )?;
            Ok(json!(decision))
        }
        "evaluate_flag" => {
            let flag_name = required_str(&args, "flag")?;
            let flag = state
                .store
                .resource_get("Flag", &principal.namespace, flag_name)?
                .ok_or_else(|| AppError::NotFound(format!("flag {flag_name}")))?;
            let spec: FlagSpec = serde_json::from_value(flag.spec.clone()).unwrap_or_default();
            Ok(json!(evaluate(
                flag_name,
                &spec,
                &EvalContext {
                    consumer: principal.name.clone(),
                    kind: principal.kind.clone(),
                    namespace: principal.namespace.clone(),
                    attributes: principal.attributes.clone(),
                }
            )))
        }
        "propose_change" => {
            let action = required_str(&args, "action")?;
            let resource = required_str(&args, "resource")?;
            let payload = args.get("payload").cloned().unwrap_or(Value::Null);
            let id = state
                .store
                .proposal_create(&principal.name, action, resource, &payload)?;
            let auth = auth_from_principal(principal);
            audit(
                state,
                &auth,
                "proposal.create",
                Some(resource),
                "allow",
                None,
                None,
                json!({"proposal": id}),
            )?;
            Ok(json!({"proposal_id": id, "status": "pending"}))
        }
        other => Err(AppError::BadRequest(format!("unknown tool '{other}'"))),
    }
}

fn required_str<'a>(args: &'a Value, key: &str) -> AppResult<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest(format!("missing required argument '{key}'")))
}

fn auth_from_principal(principal: &Principal) -> AuthContext {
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
