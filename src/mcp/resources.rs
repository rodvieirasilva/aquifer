//! MCP management tools: CRUD over the same resources as the HTTP API.
//!
//! Writes require the `admin` role and are audited. Changes are published to
//! this process's SSE hub; the `resource_events` tail propagates them to a
//! separately running server (stdio MCP case).

use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::domain::manifest::{API_VERSION, Manifest, Metadata, ResourceKind, validate};
use crate::error::{AppError, AppResult};
use crate::policy::Principal;
use crate::server::routes::{audit, publish_resource_event};
use crate::server::state::AppState;

const TOOLS: &[&str] = &[
    "list_resources",
    "get_resource",
    "create_resource",
    "update_resource",
    "delete_resource",
    "apply_manifests",
];

pub fn is_tool(name: &str) -> bool {
    TOOLS.contains(&name)
}

pub fn definitions() -> Vec<Value> {
    let crud = |name: &str, title: &str, description: &str, extra: Value, read_only: bool| {
        let mut properties = json!({
            "kind": {"type": "string", "description": "Resource kind, e.g. Source, Consumer, Grant, Policy, Item, Flag."},
            "namespace": {"type": "string", "default": "default"},
            "name": {"type": "string"}
        });
        if let Some(object) = extra.as_object() {
            for (key, value) in object {
                properties[key] = value.clone();
            }
        }
        json!({
            "name": name, "title": title, "description": description,
            "inputSchema": {"type": "object", "properties": properties, "additionalProperties": false},
            "annotations": {"readOnlyHint": read_only, "destructiveHint": name == "delete_resource", "idempotentHint": false}
        })
    };

    vec![
        crud(
            "list_resources",
            "List resources",
            "List resources of a kind. Admin only. Returns metadata and specs.",
            json!({}),
            true,
        ),
        crud(
            "get_resource",
            "Get a resource",
            "Read one resource by kind, namespace and name. Admin only.",
            json!({}),
            true,
        ),
        crud(
            "create_resource",
            "Create a resource",
            "Create or replace a resource. Admin only, audited, hot-reloaded.",
            json!({
                "spec": {"type": "object", "description": "Kind-specific spec."},
                "metadata": {"type": "object", "description": "Optional metadata: labels and x- extensions."}
            }),
            false,
        ),
        crud(
            "update_resource",
            "Update a resource",
            "Update a resource, optionally guarded by expected_revision. Admin only.",
            json!({
                "spec": {"type": "object"},
                "metadata": {"type": "object", "description": "Optional metadata: labels and x- extensions."},
                "expected_revision": {"type": "integer"}
            }),
            false,
        ),
        crud(
            "delete_resource",
            "Delete a resource",
            "Delete a resource. Admin only, audited, hot-reloaded.",
            json!({}),
            false,
        ),
        json!({
            "name": "apply_manifests",
            "title": "Apply manifests",
            "description": "Apply a list of full Aquifer manifests atomically per item. Admin only.",
            "inputSchema": {"type": "object", "properties": {
                "manifests": {"type": "array", "items": {"type": "object"}}
            }, "required": ["manifests"], "additionalProperties": false},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true}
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
        "list_resources" => {
            let kind = kind(&args)?;
            let namespace = args.get("namespace").and_then(Value::as_str);
            let items = state.store.resource_list(kind.as_str(), namespace)?;
            Ok(json!({"kind": kind.as_str(), "items": items}))
        }
        "get_resource" => {
            let (kind, namespace, name) = identity(&args)?;
            let resource = state
                .store
                .resource_get(kind.as_str(), &namespace, &name)?
                .ok_or_else(|| {
                    AppError::NotFound(format!("{namespace}/{}/{name}", kind.as_str()))
                })?;
            Ok(serde_json::to_value(resource).unwrap_or(Value::Null))
        }
        "create_resource" | "update_resource" => {
            let (kind, namespace, name) = identity(&args)?;
            let spec = args
                .get("spec")
                .cloned()
                .ok_or_else(|| AppError::BadRequest("missing 'spec'".into()))?;
            if name == "update_resource"
                && let Some(expected) = args.get("expected_revision").and_then(Value::as_i64)
                && let Some(current) = state.store.resource_get(kind.as_str(), &namespace, &name)?
                && current.revision != expected
            {
                return Err(AppError::Conflict(format!(
                    "revision is {}, expected {expected}",
                    current.revision
                )));
            }
            let metadata = metadata_value(&args, &namespace, &name);
            let stored = state.store.resource_upsert_full(
                kind.as_str(),
                &namespace,
                &name,
                &spec,
                &metadata,
            )?;
            record(state, principal, &name, &stored, false)?;
            Ok(serde_json::to_value(stored).unwrap_or(Value::Null))
        }
        "delete_resource" => {
            let (kind, namespace, name) = identity(&args)?;
            let deleted = state
                .store
                .resource_delete(kind.as_str(), &namespace, &name)?;
            if !deleted {
                return Err(AppError::NotFound(format!(
                    "{namespace}/{}/{name}",
                    kind.as_str()
                )));
            }
            let auth = auth_from(principal);
            audit(
                state,
                &auth,
                "mcp.resource.delete",
                Some(&format!("{namespace}/{}/{name}", kind.as_str())),
                "allow",
                None,
                None,
                json!({}),
            )?;
            publish_resource_event(state, kind.as_str(), &namespace, &name, true);
            Ok(json!({"deleted": true}))
        }
        "apply_manifests" => {
            let manifests = args
                .get("manifests")
                .and_then(Value::as_array)
                .cloned()
                .ok_or_else(|| AppError::BadRequest("missing 'manifests'".into()))?;
            let mut applied = Vec::new();
            for value in manifests {
                let manifest: Manifest = serde_json::from_value(value)
                    .map_err(|err| AppError::BadRequest(format!("invalid manifest: {err}")))?;
                let kind = validate(&manifest)?;
                let stored = state.store.resource_upsert_full(
                    kind.as_str(),
                    &manifest.metadata.namespace,
                    &manifest.metadata.name,
                    &manifest.spec,
                    &manifest.metadata.to_value(),
                )?;
                publish_resource_event(
                    state,
                    kind.as_str(),
                    &stored.namespace,
                    &stored.name,
                    false,
                );
                applied.push(stored.id());
            }
            let auth = auth_from(principal);
            audit(
                state,
                &auth,
                "mcp.resource.apply",
                None,
                "allow",
                None,
                None,
                json!({"applied": applied.len()}),
            )?;
            Ok(json!({"applied": applied}))
        }
        other => Err(AppError::BadRequest(format!("unknown tool '{other}'"))),
    }
}

fn require_admin(principal: &Principal) -> AppResult<()> {
    if principal.roles.iter().any(|role| role == "admin") {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "admin role required for MCP management tools".into(),
        ))
    }
}

fn kind(args: &Value) -> AppResult<ResourceKind> {
    let raw = args
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("missing 'kind'".into()))?;
    ResourceKind::parse(raw).ok_or_else(|| AppError::BadRequest(format!("unknown kind '{raw}'")))
}

/// Metadata for create/update calls: the optional `metadata` argument plus the
/// resource identity, so export can round-trip it.
fn metadata_value(args: &Value, namespace: &str, name: &str) -> Value {
    let mut metadata = args.get("metadata").cloned().unwrap_or_else(|| json!({}));
    if !metadata.is_object() {
        metadata = json!({});
    }
    if let Some(object) = metadata.as_object_mut() {
        object.insert("name".into(), json!(name));
        object.insert("namespace".into(), json!(namespace));
    }
    metadata
}

fn identity(args: &Value) -> AppResult<(ResourceKind, String, String)> {
    let kind = kind(args)?;
    let namespace = args
        .get("namespace")
        .and_then(Value::as_str)
        .unwrap_or("default")
        .to_string();
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::BadRequest("missing 'name'".into()))?
        .to_string();
    Ok((kind, namespace, name))
}

fn record(
    state: &AppState,
    principal: &Principal,
    tool: &str,
    stored: &crate::store::Resource,
    deleted: bool,
) -> AppResult<()> {
    let auth = auth_from(principal);
    audit(
        state,
        &auth,
        if tool == "update_resource" {
            "mcp.resource.update"
        } else {
            "mcp.resource.create"
        },
        Some(&stored.id()),
        "allow",
        None,
        None,
        json!({"revision": stored.revision}),
    )?;
    publish_resource_event(
        state,
        &stored.kind,
        &stored.namespace,
        &stored.name,
        deleted,
    );
    Ok(())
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

/// Exposed for tests and for future per-kind schema validation.
pub fn manifest_for(kind: &ResourceKind, namespace: &str, name: &str, spec: Value) -> Manifest {
    Manifest {
        api_version: API_VERSION.into(),
        kind: kind.as_str().into(),
        metadata: Metadata {
            name: name.into(),
            namespace: namespace.into(),
            ..Default::default()
        },
        spec,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_names_are_registered() {
        for name in TOOLS {
            assert!(is_tool(name));
        }
        assert!(!is_tool("read_config"));
        assert_eq!(definitions().len(), TOOLS.len());
    }

    #[test]
    fn identity_requires_kind_and_name() {
        assert!(identity(&json!({})).is_err());
        assert!(identity(&json!({"kind": "Flag"})).is_err());
        let (kind, namespace, name) = identity(&json!({"kind": "Flag", "name": "f"})).unwrap();
        assert_eq!(kind, ResourceKind::Flag);
        assert_eq!(namespace, "default");
        assert_eq!(name, "f");
    }

    #[test]
    fn manifest_for_uses_the_current_api_version() {
        let manifest = manifest_for(&ResourceKind::Flag, "default", "f", json!({}));
        assert_eq!(manifest.api_version, API_VERSION);
    }
}
