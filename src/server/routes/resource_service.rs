//! Shared resource CRUD services. The generic `/v1/resources/{kind}` routes,
//! the friendly `/v1/sources`-style aliases and MCP all call these functions;
//! no route re-implements storage, validation or auditing.

use axum::Json;
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::domain::manifest::{API_VERSION, Manifest, Metadata, ResourceKind};
use crate::error::{AppError, AppResult};
use crate::server::auth::{require_admin, require_manage};
use crate::server::routes::{audit, publish_resource_event};
use crate::server::state::AppState;
use crate::store::Resource;

/// Canonical kind name for a route segment (`sources`, `mcp-upstreams`, ...).
pub fn canonical_kind(raw: &str) -> AppResult<String> {
    ResourceKind::parse(raw)
        .map(|kind| kind.as_str().to_string())
        .ok_or_else(|| AppError::BadRequest(format!("unknown kind '{raw}'")))
}

pub fn list_kind(
    state: &AppState,
    auth: &AuthContext,
    kind: &str,
    namespace: Option<&str>,
) -> AppResult<Json<Value>> {
    require_admin(auth)?;
    let items = state.store.resource_list(kind, namespace)?;
    Ok(Json(json!({"kind": kind, "items": items})))
}

pub fn get_kind(
    state: &AppState,
    auth: &AuthContext,
    kind: &str,
    namespace: &str,
    name: &str,
) -> AppResult<Json<Resource>> {
    require_admin(auth)?;
    state
        .store
        .resource_get(kind, namespace, name)?
        .map(Json)
        .ok_or_else(|| AppError::NotFound(format!("{namespace}/{kind}/{name}")))
}

pub fn upsert_kind(
    state: &AppState,
    auth: &AuthContext,
    expected_kind: Option<&str>,
    manifest: Manifest,
) -> AppResult<Json<Resource>> {
    require_manage(auth)?;
    let actual = crate::schema::validate_resource(&state.store, &manifest)?;
    if let Some(expected) = expected_kind
        && actual.as_str() != expected
    {
        return Err(AppError::BadRequest(format!(
            "manifest kind '{}' does not match route kind '{expected}'",
            actual.as_str()
        )));
    }
    let resource = state.store.resource_upsert_full(
        actual.as_str(),
        &manifest.metadata.namespace,
        &manifest.metadata.name,
        &manifest.spec,
        &manifest.metadata.to_value(),
    )?;
    audit(
        state,
        auth,
        "resource.upsert",
        Some(&resource.id()),
        "allow",
        None,
        None,
        json!({"revision": resource.revision}),
    )?;
    publish_resource_event(
        state,
        actual.as_str(),
        &resource.namespace,
        &resource.name,
        false,
    );
    Ok(Json(resource))
}

pub fn delete_kind(
    state: &AppState,
    auth: &AuthContext,
    kind: &str,
    namespace: &str,
    name: &str,
) -> AppResult<(StatusCode, Json<Value>)> {
    require_manage(auth)?;
    let deleted = state.store.resource_delete(kind, namespace, name)?;
    if !deleted {
        return Err(AppError::NotFound(format!("{namespace}/{kind}/{name}")));
    }
    audit(
        state,
        auth,
        "resource.delete",
        Some(&format!("{namespace}/{kind}/{name}")),
        "allow",
        None,
        None,
        json!({}),
    )?;
    publish_resource_event(state, kind, namespace, name, true);
    Ok((StatusCode::OK, Json(json!({"deleted": true}))))
}

/// PATCH: shallow merge of top-level spec fields (`null` removes a field) and
/// of metadata keys other than the identity.
pub fn patch_kind(
    state: &AppState,
    auth: &AuthContext,
    kind: &str,
    namespace: &str,
    name: &str,
    body: Value,
) -> AppResult<Json<Resource>> {
    require_manage(auth)?;
    let existing = state
        .store
        .resource_get(kind, namespace, name)?
        .ok_or_else(|| AppError::NotFound(format!("{namespace}/{kind}/{name}")))?;

    let structured = body.get("spec").is_some() || body.get("metadata").is_some();
    let spec_patch = if structured {
        body.get("spec").cloned().unwrap_or_else(|| json!({}))
    } else {
        body.clone()
    };
    let spec_object = spec_patch
        .as_object()
        .ok_or_else(|| AppError::BadRequest("patch must be an object".into()))?;
    let mut spec = match existing.spec.clone() {
        Value::Object(map) => map,
        other => {
            return Err(AppError::BadRequest(format!(
                "{kind}/{name} spec is not an object: {other}"
            )));
        }
    };
    for (key, value) in spec_object {
        if value.is_null() {
            spec.remove(key);
        } else {
            spec.insert(key.clone(), value.clone());
        }
    }

    let mut metadata = existing.metadata.clone();
    if let Some(meta_patch) = body.get("metadata").and_then(Value::as_object) {
        if !metadata.is_object() {
            metadata = json!({});
        }
        if let Some(object) = metadata.as_object_mut() {
            for (key, value) in meta_patch {
                if matches!(key.as_str(), "name" | "namespace") {
                    continue;
                }
                if value.is_null() {
                    object.remove(key);
                } else {
                    object.insert(key.clone(), value.clone());
                }
            }
        }
    }

    let manifest = Manifest {
        api_version: API_VERSION.into(),
        kind: kind.into(),
        metadata: Metadata {
            name: name.into(),
            namespace: namespace.into(),
            labels: metadata
                .get("labels")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(|err| AppError::BadRequest(format!("invalid metadata: {err}")))?
                .unwrap_or_default(),
            extensions: metadata
                .as_object()
                .map(|object| {
                    object
                        .iter()
                        .filter(|(key, _)| key.starts_with("x-"))
                        .map(|(key, value)| (key.clone(), value.clone()))
                        .collect()
                })
                .unwrap_or_default(),
        },
        spec: Value::Object(spec),
    };
    upsert_kind(state, auth, Some(kind), manifest)
}

/// Accept either a full Manifest or `{metadata, spec}` for create/replace.
pub fn manifest_from_body(default_kind: &str, body: Value) -> AppResult<Manifest> {
    if body.get("kind").is_some() || body.get("apiVersion").is_some() {
        return serde_json::from_value(body)
            .map_err(|err| AppError::BadRequest(format!("invalid manifest: {err}")));
    }
    if body.get("metadata").is_none() && body.get("spec").is_none() {
        return Err(AppError::BadRequest(
            "expected a Manifest or an object with metadata and spec".into(),
        ));
    }
    let mut metadata_value = body.get("metadata").cloned().unwrap_or_else(|| json!({}));
    if !metadata_value.is_object() {
        metadata_value = json!({});
    }
    // PUT supplies the identity in the path; POST still needs metadata.name,
    // which manifest validation enforces after parsing.
    if let Some(object) = metadata_value.as_object_mut() {
        object.entry("name").or_insert(json!(""));
        object.entry("namespace").or_insert(json!("default"));
    }
    let metadata: Metadata = serde_json::from_value(metadata_value)
        .map_err(|err| AppError::BadRequest(format!("invalid metadata: {err}")))?;
    Ok(Manifest {
        api_version: API_VERSION.into(),
        kind: default_kind.into(),
        metadata,
        spec: body.get("spec").cloned().unwrap_or_else(|| json!({})),
    })
}

/// POST on a friendly collection: manifest or `{metadata, spec}`.
pub fn create_kind(
    state: &AppState,
    auth: &AuthContext,
    kind: &str,
    body: Value,
) -> AppResult<Json<Resource>> {
    let manifest = manifest_from_body(kind, body)?;
    upsert_kind(state, auth, Some(kind), manifest)
}

/// PUT on `/{name}`: the path identity wins over the body.
pub fn replace_kind(
    state: &AppState,
    auth: &AuthContext,
    kind: &str,
    namespace: &str,
    name: &str,
    body: Value,
) -> AppResult<Json<Resource>> {
    let mut manifest = manifest_from_body(kind, body)?;
    manifest.metadata.name = name.into();
    manifest.metadata.namespace = namespace.into();
    upsert_kind(state, auth, Some(kind), manifest)
}
