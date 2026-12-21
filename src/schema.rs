//! JSON Schema generation and validation for Aquifer manifests.
//!
//! The schema is the same one the CLI validates against and the one exported
//! for editors (`aquifer schema export`).

use schemars::JsonSchema;
use serde_json::{Map, Value, json};

use crate::domain::manifest::{
    API_VERSION, Condition, ConsumerSpec, FederationPeerSpec, FlagSpec, GrantSpec, ItemSpec,
    Manifest, McpUpstreamSpec, Metadata, PolicySpec, ResourceKind, RetentionSpec, SchemaSpec,
    SourceSpec, WebhookSpec,
};
use crate::error::AppError;
use crate::store::Store;

fn spec_schema<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or(Value::Null)
}

/// Pull `$defs` up to the document root and make object schemas strict.
fn hoist(mut schema: Value, defs: &mut Map<String, Value>) -> Value {
    if let Some(object) = schema.as_object_mut() {
        if let Some(own) = object
            .remove("$defs")
            .and_then(|value| value.as_object().cloned())
        {
            for (key, value) in own {
                defs.insert(key, value);
            }
        }
        object.remove("$schema");
        object.remove("$id");
        if object.get("type") == Some(&json!("object")) {
            object.insert("additionalProperties".into(), Value::Bool(false));
        }
    }
    schema
}

/// The unhoisted JSON Schema for one kind's spec.
fn raw_spec_schema(kind: ResourceKind) -> Value {
    match kind {
        ResourceKind::Namespace | ResourceKind::Role => json!({"type": "object"}),
        ResourceKind::Source => spec_schema::<SourceSpec>(),
        ResourceKind::Consumer => spec_schema::<ConsumerSpec>(),
        ResourceKind::Grant => spec_schema::<GrantSpec>(),
        ResourceKind::Policy => spec_schema::<PolicySpec>(),
        ResourceKind::Item => spec_schema::<ItemSpec>(),
        ResourceKind::Flag => spec_schema::<FlagSpec>(),
        ResourceKind::FederationPeer => spec_schema::<FederationPeerSpec>(),
        ResourceKind::Webhook => spec_schema::<WebhookSpec>(),
        ResourceKind::Retention => spec_schema::<RetentionSpec>(),
        ResourceKind::Schema => spec_schema::<SchemaSpec>(),
        ResourceKind::McpUpstream => spec_schema::<McpUpstreamSpec>(),
    }
}

/// One kind's spec schema as a standalone document (`$defs` included), used by
/// `GET /v1/schema/{kind}` and the generated WebUI forms.
pub fn kind_spec_schema(kind: ResourceKind) -> Value {
    let mut defs = Map::new();
    let mut schema = hoist(raw_spec_schema(kind), &mut defs);
    if let Some(object) = schema.as_object_mut() {
        object.insert(
            "$schema".into(),
            json!("https://json-schema.org/draft/2020-12/schema"),
        );
        object.insert("title".into(), json!(format!("{} spec", kind.as_str())));
        if !defs.is_empty() {
            object.insert("$defs".into(), Value::Object(defs));
        }
    }
    schema
}

/// A discriminated union: one variant per resource kind.
pub fn manifest_schema() -> Value {
    let mut defs = Map::new();
    let mut metadata = hoist(spec_schema::<Metadata>(), &mut defs);
    // `Metadata` flattens an extension map; allow only `x-` keys on top of the
    // known fields so typos are still rejected.
    if let Some(object) = metadata.as_object_mut() {
        object.insert("patternProperties".into(), json!({"^x-": {}}));
        object.insert("additionalProperties".into(), Value::Bool(false));
    }

    let mut variants = Vec::new();
    for kind in ResourceKind::ALL {
        let spec = hoist(raw_spec_schema(kind), &mut defs);
        variants.push(json!({
            "type": "object",
            "required": ["apiVersion", "kind", "metadata", "spec"],
            "properties": {
                "apiVersion": {"const": API_VERSION},
                "kind": {"const": kind.as_str()},
                "metadata": metadata,
                "spec": spec
            },
            "additionalProperties": false
        }));
    }

    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://rodvieirasilva.github.io/aquifer/v1/manifest.schema.json",
        "title": "Aquifer manifest",
        "description": "One Aquifer resource manifest.",
        "oneOf": variants,
        "$defs": defs
    })
}

pub fn validate_value(value: &Value) -> Result<(), Vec<String>> {
    let schema = manifest_schema();
    let validator =
        jsonschema::validator_for(&schema).map_err(|err| vec![format!("schema: {err}")])?;
    let errors: Vec<String> = validator
        .iter_errors(value)
        .map(|error| format!("{error} at {}", error.instance_path()))
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Check that a JSON Schema document itself is valid.
pub fn validate_jsonschema(schema: &Value) -> Result<(), AppError> {
    jsonschema::validator_for(schema)
        .map(|_| ())
        .map_err(|err| AppError::BadRequest(format!("invalid JSON Schema: {err}")))
}

/// Built-in manifest validation plus every enabled custom `Schema` in the
/// resource's namespace. This is the gate used by apply/upsert/MCP.
pub fn validate_resource(
    store: &Store,
    manifest: &Manifest,
) -> crate::error::AppResult<ResourceKind> {
    let kind = crate::domain::manifest::validate(manifest)?;
    if kind == ResourceKind::Schema {
        return Ok(kind);
    }
    for resource in store.resource_list("Schema", Some(&manifest.metadata.namespace))? {
        let Ok(spec) = serde_json::from_value::<SchemaSpec>(resource.spec.clone()) else {
            continue;
        };
        if !spec.enabled || (spec.target != kind.as_str() && spec.target != "*") {
            continue;
        }
        if let Some(pattern) = &spec.name_pattern
            && !name_matches(pattern, &manifest.metadata.name)
        {
            continue;
        }
        let validator = jsonschema::validator_for(&spec.schema).map_err(|err| {
            AppError::BadRequest(format!("Schema/{}: invalid schema: {err}", resource.name))
        })?;
        let errors: Vec<String> = validator
            .iter_errors(&manifest.spec)
            .map(|error| format!("{error} at {}", error.instance_path()))
            .collect();
        if !errors.is_empty() {
            return Err(AppError::BadRequest(format!(
                "Schema/{} rejected {}/{}: {}",
                resource.name,
                kind.as_str(),
                manifest.metadata.name,
                errors.join("; ")
            )));
        }
    }
    Ok(kind)
}

fn name_matches(pattern: &str, name: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix('*') {
        name.starts_with(prefix)
    } else if let Some(suffix) = pattern.strip_prefix('*') {
        name.ends_with(suffix)
    } else {
        name == pattern
    }
}

/// The schema of a single condition, useful for docs and tests.
pub fn condition_schema() -> Value {
    serde_json::to_value(schemars::schema_for!(Condition)).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_a_valid_manifest() {
        let value = json!({
            "apiVersion": API_VERSION,
            "kind": "Source",
            "metadata": {"name": "env"},
            "spec": {"type": "env", "files": [".env"], "prefix": "apps"}
        });
        assert_eq!(validate_value(&value), Ok(()));
    }

    #[test]
    fn rejects_unknown_fields_and_kinds() {
        let typo = json!({
            "apiVersion": API_VERSION,
            "kind": "Source",
            "metadata": {"name": "env"},
            "spec": {"type": "env", "filez": [".env"]}
        });
        assert!(validate_value(&typo).is_err());

        let bad_kind = json!({
            "apiVersion": API_VERSION,
            "kind": "Nope",
            "metadata": {"name": "x"},
            "spec": {}
        });
        assert!(validate_value(&bad_kind).is_err());

        let bad_version = json!({
            "apiVersion": "aquifer.dev/v0",
            "kind": "Source",
            "metadata": {"name": "x"},
            "spec": {"type": "env"}
        });
        assert!(validate_value(&bad_version).is_err());
    }

    #[test]
    fn metadata_accepts_x_extensions_only() {
        let manifest = |metadata: Value| {
            json!({
                "apiVersion": API_VERSION,
                "kind": "Consumer",
                "metadata": metadata,
                "spec": {"kind": "human"}
            })
        };
        assert_eq!(
            validate_value(&manifest(json!({"name": "alice", "x-owner": "platform"}))),
            Ok(())
        );
        assert!(validate_value(&manifest(json!({"name": "alice", "owner": "platform"}))).is_err());
    }

    #[test]
    fn schema_is_a_union_of_every_kind() {
        let schema = manifest_schema();
        assert_eq!(schema["oneOf"].as_array().unwrap().len(), 13);
        assert!(schema["$defs"].is_object());
        assert!(condition_schema().is_object());
    }
}
