//! OpenAPI 3.1 document and a dependency-free API reference page.
//!
//! The document is checked in at `docs/openapi.json`; a test asserts every
//! route declared in the router appears in it.

use std::sync::OnceLock;

use axum::Json;
use axum::response::Html;
use serde_json::Value;

pub const OPENAPI: &str = include_str!("../../../docs/openapi.json");

fn document() -> &'static Value {
    static DOC: OnceLock<Value> = OnceLock::new();
    DOC.get_or_init(|| serde_json::from_str(OPENAPI).expect("docs/openapi.json is valid JSON"))
}

pub async fn spec() -> Json<Value> {
    Json(document().clone())
}

pub async fn docs() -> Html<&'static str> {
    Html(include_str!("../../../docs/api.html"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::routes::friendly;

    /// Every string literal passed to `.route(...)` in a router source.
    fn route_literals(source: &str) -> Vec<String> {
        let mut paths = Vec::new();
        let mut rest = source;
        while let Some(index) = rest.find(".route(") {
            let after = &rest[index + ".route(".len()..];
            let trimmed = after.trim_start();
            if let Some(stripped) = trimmed.strip_prefix('"')
                && let Some(end) = stripped.find('"')
            {
                paths.push(stripped[..end].to_string());
            }
            rest = after;
        }
        paths
    }

    fn is_public(path: &str) -> bool {
        [
            "/healthz",
            "/readyz",
            "/version",
            "/metrics",
            "/.well-known",
            "/openapi.json",
            "/docs",
        ]
        .iter()
        .any(|prefix| path == *prefix || path.starts_with(&format!("{prefix}/")))
    }

    #[test]
    fn every_router_path_is_documented() {
        let paths = document()["paths"]
            .as_object()
            .expect("paths object in OpenAPI");
        for literal in route_literals(include_str!("mod.rs")) {
            let path = if is_public(&literal) {
                literal
            } else {
                format!("/v1{literal}")
            };
            assert!(
                paths.contains_key(&path),
                "missing {path} in docs/openapi.json"
            );
        }
        for (segment, _) in friendly::RESOURCES {
            for path in [format!("/v1/{segment}"), format!("/v1/{segment}/{{name}}")] {
                assert!(
                    paths.contains_key(&path),
                    "missing friendly path {path} in docs/openapi.json"
                );
            }
        }
    }

    #[test]
    fn document_is_openapi_31() {
        let doc = document();
        assert_eq!(doc["openapi"], "3.1.0");
        assert!(doc["info"]["title"].is_string());
        assert!(doc["components"]["securitySchemes"]["bearerAuth"].is_object());
        assert!(doc["components"]["schemas"]["Problem"].is_object());
        for (path, item) in doc["paths"].as_object().unwrap() {
            assert!(path.starts_with('/'), "path {path}");
            let methods = item.as_object().unwrap();
            assert!(!methods.is_empty(), "no methods for {path}");
            for (method, operation) in methods {
                assert!(
                    operation.get("responses").is_some(),
                    "{method} {path} has no responses"
                );
            }
        }
    }
}
