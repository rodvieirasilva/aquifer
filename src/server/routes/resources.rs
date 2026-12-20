//! Declarative resource CRUD and apply/plan/export.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::domain::manifest::{
    API_VERSION, Manifest, Metadata, ResourceKind, validate as validate_manifest,
};
use crate::error::{AppError, AppResult};
use crate::server::auth::{require_admin, require_manage};
use crate::server::routes::{audit, publish_resource_event};
use crate::server::state::AppState;
use crate::store::Resource;

#[derive(Debug, Deserialize, Default)]
pub struct NamespaceQuery {
    pub namespace: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct OneQuery {
    pub namespace: Option<String>,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct ApplyBody {
    pub manifests: Vec<Manifest>,
    #[serde(default)]
    pub prune: bool,
}

fn canonical_kind(raw: &str) -> AppResult<String> {
    ResourceKind::parse(raw)
        .map(|kind| kind.as_str().to_string())
        .ok_or_else(|| AppError::BadRequest(format!("unknown kind '{raw}'")))
}

pub async fn list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(kind): Path<String>,
    Query(query): Query<NamespaceQuery>,
) -> AppResult<Json<Value>> {
    require_admin(&auth)?;
    let kind = canonical_kind(&kind)?;
    let items = state
        .store
        .resource_list(&kind, query.namespace.as_deref())?;
    Ok(Json(json!({"kind": kind, "items": items})))
}

pub async fn get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(kind): Path<String>,
    Query(query): Query<OneQuery>,
) -> AppResult<Json<Resource>> {
    require_admin(&auth)?;
    let kind = canonical_kind(&kind)?;
    let namespace = query.namespace.unwrap_or_else(|| "default".into());
    state
        .store
        .resource_get(&kind, &namespace, &query.name)?
        .map(Json)
        .ok_or_else(|| AppError::NotFound(format!("{namespace}/{kind}/{}", query.name)))
}

pub async fn upsert(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(kind): Path<String>,
    Json(manifest): Json<Manifest>,
) -> AppResult<Json<Resource>> {
    require_manage(&auth)?;
    let expected = canonical_kind(&kind)?;
    let actual = validate_manifest(&manifest)?;
    if actual.as_str() != expected {
        return Err(AppError::BadRequest(format!(
            "manifest kind '{}' does not match route kind '{expected}'",
            actual.as_str()
        )));
    }
    let resource = state.store.resource_upsert(
        actual.as_str(),
        &manifest.metadata.namespace,
        &manifest.metadata.name,
        &manifest.spec,
    )?;
    audit(
        &state,
        &auth,
        "resource.upsert",
        Some(&resource.id()),
        "allow",
        None,
        None,
        json!({"revision": resource.revision}),
    )?;
    publish_resource_event(
        &state,
        actual.as_str(),
        &resource.namespace,
        &resource.name,
        false,
    );
    Ok(Json(resource))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(kind): Path<String>,
    Query(query): Query<OneQuery>,
) -> AppResult<(StatusCode, Json<Value>)> {
    require_manage(&auth)?;
    let kind = canonical_kind(&kind)?;
    let namespace = query.namespace.unwrap_or_else(|| "default".into());
    let deleted = state
        .store
        .resource_delete(&kind, &namespace, &query.name)?;
    if !deleted {
        return Err(AppError::NotFound(format!(
            "{namespace}/{kind}/{}",
            query.name
        )));
    }
    audit(
        &state,
        &auth,
        "resource.delete",
        Some(&format!("{namespace}/{kind}/{}", query.name)),
        "allow",
        None,
        None,
        json!({}),
    )?;
    publish_resource_event(&state, &kind, &namespace, &query.name, true);
    Ok((StatusCode::OK, Json(json!({"deleted": true}))))
}

pub async fn apply(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<ApplyBody>,
) -> AppResult<Json<Value>> {
    require_manage(&auth)?;
    let mut applied = Vec::new();
    for manifest in &body.manifests {
        let kind = validate_manifest(manifest)?;
        let resource = state.store.resource_upsert(
            kind.as_str(),
            &manifest.metadata.namespace,
            &manifest.metadata.name,
            &manifest.spec,
        )?;
        publish_resource_event(
            &state,
            kind.as_str(),
            &resource.namespace,
            &resource.name,
            false,
        );
        applied.push(resource.id());
    }
    if body.prune {
        prune(&state, &body.manifests)?;
    }
    audit(
        &state,
        &auth,
        "apply",
        None,
        "allow",
        None,
        None,
        json!({"applied": applied.len(), "prune": body.prune}),
    )?;
    Ok(Json(json!({"applied": applied})))
}

pub async fn plan(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<ApplyBody>,
) -> AppResult<Json<Value>> {
    require_manage(&auth)?;
    let mut changes = Vec::new();
    for manifest in &body.manifests {
        let kind = validate_manifest(manifest)?;
        let existing = state.store.resource_get(
            kind.as_str(),
            &manifest.metadata.namespace,
            &manifest.metadata.name,
        )?;
        let action = match &existing {
            None => "create",
            Some(resource) if resource.spec == manifest.spec => "unchanged",
            Some(_) => "update",
        };
        changes.push(json!({
            "kind": kind.as_str(),
            "namespace": manifest.metadata.namespace,
            "name": manifest.metadata.name,
            "action": action,
        }));
    }
    Ok(Json(json!({"changes": changes})))
}

pub async fn export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<NamespaceQuery>,
) -> AppResult<Json<Value>> {
    require_admin(&auth)?;
    let mut manifests = Vec::new();
    for kind in [
        "Namespace",
        "Source",
        "Consumer",
        "Role",
        "Grant",
        "Policy",
        "Item",
        "Flag",
        "FederationPeer",
    ] {
        for resource in state
            .store
            .resource_list(kind, query.namespace.as_deref())?
        {
            manifests.push(to_manifest(resource));
        }
    }
    Ok(Json(json!({"manifests": manifests})))
}

pub async fn validate(Json(body): Json<ApplyBody>) -> AppResult<Json<Value>> {
    let mut errors = Vec::new();
    for (index, manifest) in body.manifests.iter().enumerate() {
        if let Err(err) = validate_manifest(manifest) {
            errors.push(json!({"index": index, "error": err.to_string()}));
        }
    }
    Ok(Json(json!({"valid": errors.is_empty(), "errors": errors})))
}

pub async fn namespaces(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> AppResult<Json<Value>> {
    require_admin(&auth)?;
    Ok(Json(json!({"namespaces": state.store.namespaces()?})))
}

fn to_manifest(resource: Resource) -> Manifest {
    Manifest {
        api_version: API_VERSION.into(),
        kind: resource.kind,
        metadata: Metadata {
            name: resource.name,
            namespace: resource.namespace,
            labels: Default::default(),
        },
        spec: resource.spec,
    }
}

/// Delete resources of the kinds/namespaces present in the input but absent
/// from it. Never prunes a kind or namespace the caller did not touch.
fn prune(state: &AppState, manifests: &[Manifest]) -> AppResult<()> {
    use std::collections::BTreeSet;
    let mut keep = BTreeSet::new();
    let mut scopes = BTreeSet::new();
    for manifest in manifests {
        keep.insert(format!(
            "{}/{}/{}",
            manifest.metadata.namespace, manifest.kind, manifest.metadata.name
        ));
        scopes.insert((manifest.metadata.namespace.clone(), manifest.kind.clone()));
    }
    for (namespace, kind) in scopes {
        for resource in state.store.resource_list(&kind, Some(&namespace))? {
            let id = format!("{}/{}/{}", resource.namespace, resource.kind, resource.name);
            if !keep.contains(&id) {
                state
                    .store
                    .resource_delete(&kind, &namespace, &resource.name)?;
                publish_resource_event(state, &kind, &namespace, &resource.name, true);
            }
        }
    }
    Ok(())
}
