//! JSON Schema generation and validation for Aquifer manifests.
//!
//! The schema is the same one the CLI validates against and the one exported
//! for editors (`aquifer schema export`).

use schemars::JsonSchema;
use serde_json::{Map, Value, json};

use crate::domain::manifest::{
    API_VERSION, Condition, ConsumerSpec, FederationPeerSpec, FlagSpec, GrantSpec, ItemSpec,
    Metadata, PolicySpec, SourceSpec,
};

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

/// A discriminated union: one variant per resource kind.
pub fn manifest_schema() -> Value {
    let mut defs = Map::new();
    let metadata = hoist(spec_schema::<Metadata>(), &mut defs);
    let specs: Vec<(&str, Value)> = vec![
        ("Namespace", json!({"type": "object"})),
        ("Source", spec_schema::<SourceSpec>()),
        ("Consumer", spec_schema::<ConsumerSpec>()),
        ("Role", json!({"type": "object"})),
        ("Grant", spec_schema::<GrantSpec>()),
        ("Policy", spec_schema::<PolicySpec>()),
        ("Item", spec_schema::<ItemSpec>()),
        ("Flag", spec_schema::<FlagSpec>()),
        ("FederationPeer", spec_schema::<FederationPeerSpec>()),
    ];

    let mut variants = Vec::new();
    for (kind, schema) in specs {
        let spec = hoist(schema, &mut defs);
        variants.push(json!({
            "type": "object",
            "required": ["apiVersion", "kind", "metadata", "spec"],
            "properties": {
                "apiVersion": {"const": API_VERSION},
                "kind": {"const": kind},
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
    fn schema_is_a_union_of_every_kind() {
        let schema = manifest_schema();
        assert_eq!(schema["oneOf"].as_array().unwrap().len(), 9);
        assert!(schema["$defs"].is_object());
        assert!(condition_schema().is_object());
    }
}
