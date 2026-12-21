mod common;

use axum::http::StatusCode;
use common::{request, send, setup};
use serde_json::{Value, json};

#[tokio::test]
async fn health_and_whoami() {
    let harness = setup().await;
    let (status, _) = send(
        &harness.router,
        request("GET", "/healthz", None, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send(
        &harness.router,
        request("GET", "/v1/auth/whoami", Some(&harness.admin), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["consumer"], "admin");
    assert_eq!(body["admin"], true);

    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/auth/whoami", None, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn secret_read_is_policy_gated() {
    let harness = setup().await;
    let env_file = harness.dir.path().join(".env");
    std::fs::write(&env_file, "BILLING__DB_PASSWORD=secret-value\n").unwrap();

    let source = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Source",
        "metadata": {"name": "env", "namespace": "default"},
        "spec": {"type": "env", "files": [env_file.to_string_lossy()], "prefix": "apps"}
    });
    let (status, _) = send(
        &harness.router,
        request("POST", "/v1/resources/Source", Some(&harness.admin), source),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let consumer = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Consumer",
        "metadata": {"name": "alice", "namespace": "default"},
        "spec": {"kind": "service"}
    });
    let (status, _) = send(
        &harness.router,
        request(
            "POST",
            "/v1/resources/Consumer",
            Some(&harness.admin),
            consumer,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let grant = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Grant",
        "metadata": {"name": "billing-read", "namespace": "default"},
        "spec": {"consumer": "alice", "resource": "apps/billing", "actions": ["read"]}
    });
    let (status, _) = send(
        &harness.router,
        request("POST", "/v1/resources/Grant", Some(&harness.admin), grant),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/auth/token",
            Some(&harness.admin),
            json!({"consumer": "alice", "scopes": ["read"]}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let alice = body["token"].as_str().unwrap().to_string();

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/read",
            Some(&alice),
            json!({"paths": ["apps/billing/db_password"]}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["entries"][0]["value"], "secret-value");
    assert_eq!(body["entries"][0]["allowed"], true);

    // The audit trail records the decision, never the value.
    let (_, audit) = send(
        &harness.router,
        request(
            "GET",
            "/v1/audit?limit=50",
            Some(&harness.admin),
            Value::Null,
        ),
    )
    .await;
    assert!(
        !audit.to_string().contains("secret-value"),
        "audit leaked a value"
    );

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/read",
            Some(&alice),
            json!({"paths": ["apps/other/value"]}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["entries"][0]["allowed"], false);

    // A deny policy for the caller's IP overrides the grant.
    let deny = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Policy",
        "metadata": {"name": "deny-local", "namespace": "default"},
        "spec": {
            "effect": "deny", "action": ["read"], "resource": {"path": "apps/billing/*"},
            "conditions": [{"type": "source_ip_cidr", "cidrs": ["127.0.0.0/8"]}], "enabled": true
        }
    });
    let (status, _) = send(
        &harness.router,
        request("POST", "/v1/resources/Policy", Some(&harness.admin), deny),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/read",
            Some(&alice),
            json!({"paths": ["apps/billing/db_password"]}),
        ),
    )
    .await;
    assert_eq!(body["entries"][0]["allowed"], false);
    assert!(
        body["entries"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("deny-local")
    );
}

#[tokio::test]
async fn flags_evaluate_deterministically() {
    let harness = setup().await;
    let flag = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Flag",
        "metadata": {"name": "new-ui", "namespace": "default"},
        "spec": {
            "type": "boolean", "default": false, "enabled": true,
            "rules": [{"when": {"consumer_kind": "service"}, "value": true}]
        }
    });
    let (status, _) = send(
        &harness.router,
        request("POST", "/v1/resources/Flag", Some(&harness.admin), flag),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/flags/evaluate",
            Some(&harness.admin),
            json!({"flag": "new-ui", "context": {"kind": "service", "consumer": "billing"}}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["evaluations"][0]["value"], true);
    assert_eq!(body["evaluations"][0]["reason"], "rule:0");
}

#[tokio::test]
async fn friendly_flag_crud_shares_the_generic_service() {
    let harness = setup().await;
    let admin = Some(harness.admin.as_str());
    let flag = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Flag",
        "metadata": {"name": "friendly-flag", "namespace": "default"},
        "spec": {"type": "boolean", "default": false, "enabled": true}
    });

    let (status, body) = send(&harness.router, request("POST", "/v1/flags", admin, flag)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["name"], "friendly-flag");
    assert_eq!(body["revision"], 1);

    let (status, body) = send(
        &harness.router,
        request(
            "GET",
            "/v1/flags/friendly-flag?namespace=default",
            admin,
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["spec"]["enabled"], true);

    let (status, body) = send(
        &harness.router,
        request(
            "PATCH",
            "/v1/flags/friendly-flag",
            admin,
            json!({"spec": {"enabled": false, "default": true}}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["spec"]["enabled"], false);
    assert_eq!(body["spec"]["default"], true);
    // Untouched fields survive the shallow merge.
    assert_eq!(body["spec"]["type"], "boolean");
    assert_eq!(body["revision"], 2);

    // A metadata-only patch never leaks into the spec.
    let (status, body) = send(
        &harness.router,
        request(
            "PATCH",
            "/v1/flags/friendly-flag",
            admin,
            json!({"metadata": {"labels": {"team": "core"}}}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["metadata"]["labels"]["team"], "core");
    assert!(body["spec"].get("metadata").is_none());
    assert_eq!(body["spec"]["enabled"], false);

    let (_, body) = send(
        &harness.router,
        request("GET", "/v1/flags", admin, Value::Null),
    )
    .await;
    assert_eq!(body["kind"], "Flag");
    assert_eq!(body["items"].as_array().unwrap().len(), 1);

    // Create/replace from {metadata, spec} instead of a full manifest.
    let (status, body) = send(
        &harness.router,
        request(
            "PUT",
            "/v1/flags/friendly-flag?namespace=default",
            admin,
            json!({"metadata": {"labels": {"team": "platform"}}, "spec": {"type": "string", "default": "a"}}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["spec"]["type"], "string");
    assert_eq!(body["metadata"]["labels"]["team"], "platform");

    let (status, _) = send(
        &harness.router,
        request(
            "DELETE",
            "/v1/flags/friendly-flag?namespace=default",
            admin,
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/flags/friendly-flag", admin, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn friendly_routes_keep_admin_and_manage_gates() {
    let harness = setup().await;
    let consumer = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Consumer",
        "metadata": {"name": "reader", "namespace": "default"},
        "spec": {"kind": "service"}
    });
    send(
        &harness.router,
        request(
            "POST",
            "/v1/resources/Consumer",
            Some(&harness.admin),
            consumer,
        ),
    )
    .await;
    let token = common::token_for(&harness, "reader", &["read", "write"]).await;

    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/sources", Some(&token), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "listing requires admin");
}

#[tokio::test]
async fn schema_endpoints_serve_manifest_and_kind_schemas() {
    let harness = setup().await;
    let admin = Some(harness.admin.as_str());

    let (status, body) = send(
        &harness.router,
        request("GET", "/v1/schema", admin, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["oneOf"].as_array().unwrap().len(), 13);

    let (status, body) = send(
        &harness.router,
        request("GET", "/v1/schema/Flag", admin, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["properties"]["enabled"].is_object());
    assert!(body["properties"]["rules"].is_object());
    assert_eq!(body["title"], "Flag spec");

    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/schema/Nope", admin, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn mcp_token_tools_create_list_and_revoke() {
    let harness = setup().await;
    let admin = Some(harness.admin.as_str());
    let consumer = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Consumer",
        "metadata": {"name": "agent", "namespace": "default"},
        "spec": {"kind": "agent"}
    });
    send(
        &harness.router,
        request("POST", "/v1/resources/Consumer", admin, consumer),
    )
    .await;

    let mcp_call = |name: &str, arguments: Value| {
        json!({"jsonrpc": "2.0", "id": 1,
               "method": "tools/call", "params": {"name": name, "arguments": arguments}})
    };
    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            mcp_call(
                "create_token",
                json!({"consumer": "agent", "scopes": ["read"], "ttl": "1h"}),
            ),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let created = &body["result"]["structuredContent"];
    let token = created["token"].as_str().unwrap().to_string();
    let prefix = created["credential"]["prefix"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(created["credential"].get("hash").is_none());

    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            mcp_call("list_tokens", json!({"consumer": "agent"})),
        ),
    )
    .await;
    let tokens = body["result"]["structuredContent"]["tokens"]
        .as_array()
        .unwrap();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0]["prefix"], prefix);
    assert!(tokens[0].get("hash").is_none());

    // The freshly issued token authenticates.
    let (status, body) = send(
        &harness.router,
        request("GET", "/v1/auth/whoami", Some(&token), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["consumer"], "agent");

    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            mcp_call("revoke_token", json!({"prefix": prefix})),
        ),
    )
    .await;
    assert_eq!(body["result"]["structuredContent"]["revoked"], true);

    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/auth/whoami", Some(&token), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn openapi_and_docs_are_served() {
    let harness = setup().await;

    let (status, body) = send(
        &harness.router,
        request("GET", "/openapi.json", None, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["openapi"], "3.1.0");
    assert!(body["paths"]["/v1/flags"]["get"].is_object());
    assert!(body["components"]["securitySchemes"]["bearerAuth"].is_object());

    let (status, _) = send(&harness.router, request("GET", "/docs", None, Value::Null)).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn federation_reads_are_delegated_and_policed() {
    let harness = setup().await;
    let env_file = harness.dir.path().join("edge.env");
    std::fs::write(&env_file, "APP__TOKEN=abc123\n").unwrap();

    let source = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Source",
        "metadata": {"name": "edge-env", "namespace": "default"},
        "spec": {"type": "env", "files": [env_file.to_string_lossy()], "prefix": "edge"}
    });
    send(
        &harness.router,
        request("POST", "/v1/resources/Source", Some(&harness.admin), source),
    )
    .await;

    let consumer = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Consumer",
        "metadata": {"name": "edge", "namespace": "default"},
        "spec": {"kind": "peer", "roles": ["peer"]}
    });
    send(
        &harness.router,
        request(
            "POST",
            "/v1/resources/Consumer",
            Some(&harness.admin),
            consumer,
        ),
    )
    .await;

    let grant = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Grant",
        "metadata": {"name": "peer-read", "namespace": "default"},
        "spec": {"role": "peer", "resource": "edge", "actions": ["read"]}
    });
    send(
        &harness.router,
        request("POST", "/v1/resources/Grant", Some(&harness.admin), grant),
    )
    .await;

    let peer = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "FederationPeer",
        "metadata": {"name": "edge", "namespace": "default"},
        "spec": {"endpoint": "http://127.0.0.1:8766", "paths": ["edge/*"], "direction": "pull"}
    });
    send(
        &harness.router,
        request(
            "POST",
            "/v1/resources/FederationPeer",
            Some(&harness.admin),
            peer,
        ),
    )
    .await;

    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/auth/token",
            Some(&harness.admin),
            json!({"consumer": "edge", "kind": "peer", "scopes": ["peer:edge"]}),
        ),
    )
    .await;
    let peer_token = body["token"].as_str().unwrap().to_string();

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/federation/read",
            Some(&peer_token),
            json!({"paths": ["edge/app/token", "apps/billing/db_password"]}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["entries"][0]["value"], "abc123");
    assert_eq!(body["entries"][0]["allowed"], true);
    assert_eq!(body["entries"][1]["allowed"], false);
    assert!(
        body["entries"][1]["reason"]
            .as_str()
            .unwrap()
            .contains("not delegated")
    );
}
