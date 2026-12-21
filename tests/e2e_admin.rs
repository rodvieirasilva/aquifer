//! Broader API surface: ops, declarative admin, decisions, MCP, SSE.

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::{apply, request, send, setup, start_mcp_upstream, token_for};
use serde_json::{Value, json};
use tokio_stream::StreamExt;
use tower::ServiceExt;

#[tokio::test]
async fn ops_and_declarative_admin() {
    let harness = setup().await;
    let admin = Some(harness.admin.as_str());

    for uri in [
        "/version",
        "/readyz",
        "/metrics",
        "/.well-known/aquifer.json",
    ] {
        let (status, _) = send(&harness.router, request("GET", uri, None, Value::Null)).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
    }

    let (status, body) = send(
        &harness.router,
        request("GET", "/v1/namespaces", admin, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body["namespaces"]
            .as_array()
            .unwrap()
            .contains(&json!("default"))
    );

    let manifest = json!({
        "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Flag",
        "metadata": {"name": "admin-flag", "namespace": "default"},
        "spec": {"type": "boolean", "default": false, "enabled": true}
    });
    let (status, _) = send(
        &harness.router,
        request("POST", "/v1/apply", admin, json!({"manifests": [manifest]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &harness.router,
        request("POST", "/v1/plan", admin, json!({"manifests": [manifest]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/validate",
            admin,
            json!({"manifests": [manifest]}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["valid"], true);

    let (status, body) = send(
        &harness.router,
        request("GET", "/v1/export", admin, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body["manifests"].as_array().unwrap().is_empty());

    let (status, body) = send(
        &harness.router,
        request("GET", "/v1/resources/Flag", admin, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"].as_array().unwrap().len(), 1);

    let (status, _) = send(
        &harness.router,
        request(
            "GET",
            "/v1/resources/Flag/one?namespace=default&name=admin-flag",
            admin,
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &harness.router,
        request(
            "DELETE",
            "/v1/resources/Flag/one?namespace=default&name=admin-flag",
            admin,
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/auth/token",
            admin,
            json!({"consumer": "admin", "scopes": ["read"]}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let prefix = body["credential"]["prefix"].as_str().unwrap().to_string();
    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/auth/tokens?consumer=admin", admin, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &harness.router,
        request(
            "DELETE",
            &format!("/v1/auth/tokens/{prefix}"),
            admin,
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send(
        &harness.router,
        request("GET", "/v1/audit?limit=5", admin, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body["records"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn auth_and_error_paths() {
    let harness = setup().await;

    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/auth/whoami", None, Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/auth/whoami", Some("aq_nope_nope"), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    apply(
        &harness,
        "Consumer",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Consumer",
            "metadata": {"name": "bob", "namespace": "default"},
            "spec": {"kind": "human"}
        }),
    )
    .await;
    let bob = token_for(&harness, "bob", &["read"]).await;

    let (status, _) = send(
        &harness.router,
        request(
            "POST",
            "/v1/resources/Source",
            Some(&bob),
            json!({
                "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Source",
                "metadata": {"name": "x", "namespace": "default"}, "spec": {"type": "env"}
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    for uri in ["/v1/resources/Source", "/v1/export", "/v1/namespaces"] {
        let (status, _) = send(
            &harness.router,
            request("GET", uri, Some(&bob), Value::Null),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }

    let (status, _) = send(
        &harness.router,
        request(
            "POST",
            "/v1/resources/Source",
            Some(&harness.admin),
            json!({
                "kind": "Source", "metadata": {"name": ""}, "spec": {}
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = send(
        &harness.router,
        request(
            "GET",
            "/v1/resources/Source/one?namespace=default&name=missing",
            Some(&harness.admin),
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/nope", Some(&harness.admin), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn bundle_source_health_policy_tests_and_flags() {
    let harness = setup().await;
    let env_file = harness.dir.path().join(".env");
    std::fs::write(&env_file, "BILLING__DB_PASSWORD=secret-value\n").unwrap();

    apply(
        &harness,
        "Source",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Source",
            "metadata": {"name": "env1", "namespace": "default"},
            "spec": {"type": "env", "files": [env_file.to_string_lossy()], "prefix": "apps"}
        }),
    )
    .await;
    apply(
        &harness,
        "Consumer",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Consumer",
            "metadata": {"name": "carol", "namespace": "default"},
            "spec": {"kind": "service"}
        }),
    )
    .await;
    apply(
        &harness,
        "Grant",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Grant",
            "metadata": {"name": "carol-read", "namespace": "default"},
            "spec": {"consumer": "carol", "resource": "apps/billing", "actions": ["read"]}
        }),
    )
    .await;
    apply(
        &harness,
        "Flag",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Flag",
            "metadata": {"name": "carol-flag", "namespace": "default"},
            "spec": {"type": "boolean", "default": false, "enabled": true,
                     "rules": [{"when": {"consumer_kind": "service"}, "value": true}]}
        }),
    )
    .await;
    let carol = token_for(&harness, "carol", &["read"]).await;

    let (status, body) = send(
        &harness.router,
        request(
            "GET",
            "/v1/bundle?prefix=apps&limit=10",
            Some(&carol),
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let entries = body["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["value"], "secret-value");

    let (status, body) = send(
        &harness.router,
        request(
            "GET",
            "/v1/sources/env1/health",
            Some(&harness.admin),
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "healthy");
    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/sources/env1/test",
            Some(&harness.admin),
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["keys"], 1);

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/read",
            Some(&harness.admin),
            json!({
                "paths": ["apps/billing/db_password"], "consumer": "carol", "reason": "test"
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["entries"][0]["value"], "secret-value");

    let (status, body) = send(
        &harness.router,
        request("POST", "/v1/policy/test", Some(&harness.admin), json!({
            "cases": [
                {"name": "granted", "consumer": "carol", "action": "read", "path": "apps/billing/db_password", "expect": true},
                {"name": "other", "consumer": "carol", "action": "read", "path": "apps/other/x", "expect": false}
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["failed"], 0);

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/flags/evaluate",
            Some(&carol),
            json!({
                "context": {"consumer": "carol", "kind": "service"}
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["evaluations"][0]["value"], true);
    assert_eq!(body["evaluations"][0]["reason"], "rule:0");
}

#[tokio::test]
async fn mcp_http_tools() {
    let harness = setup().await;
    let admin = Some(harness.admin.as_str());

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["result"]["serverInfo"]["name"], "aquifer");

    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        ),
    )
    .await;
    assert!(body["result"]["tools"].as_array().unwrap().len() >= 11);

    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            json!({
                "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": {"name": "list_paths", "arguments": {}}
            }),
        ),
    )
    .await;
    assert!(body["result"]["structuredContent"]["paths"].is_array());

    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": {"name": "propose_change", "arguments": {
                    "action": "upsert", "resource": "Flag/f2", "payload": {"enabled": true}
                }}
            }),
        ),
    )
    .await;
    assert!(body["result"]["structuredContent"]["proposal_id"].is_string());

    let mcp_call = |name: &str, arguments: Value| {
        json!({"jsonrpc": "2.0", "id": 9,
               "method": "tools/call", "params": {"name": name, "arguments": arguments}})
    };
    let (_, body) = send(
        &harness.router,
        request("POST", "/v1/mcp", admin, mcp_call("create_resource", json!({
            "kind": "Consumer", "namespace": "default", "name": "mcp-bob", "spec": {"kind": "human"}
        }))),
    )
    .await;
    assert_eq!(body["result"]["structuredContent"]["name"], "mcp-bob");
    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            mcp_call(
                "get_resource",
                json!({
                    "kind": "Consumer", "namespace": "default", "name": "mcp-bob"
                }),
            ),
        ),
    )
    .await;
    assert_eq!(body["result"]["structuredContent"]["revision"], 1);
    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            mcp_call(
                "list_resources",
                json!({
                    "kind": "Consumer", "namespace": "default"
                }),
            ),
        ),
    )
    .await;
    assert!(
        body["result"]["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["name"] == "mcp-bob")
    );
    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp",
            admin,
            mcp_call(
                "delete_resource",
                json!({
                    "kind": "Consumer", "namespace": "default", "name": "mcp-bob"
                }),
            ),
        ),
    )
    .await;
    assert_eq!(body["result"]["structuredContent"]["deleted"], true);
}

#[tokio::test]
async fn mcp_proxy_forwards_only_after_policy_allows() {
    let harness = setup().await;
    let upstream = start_mcp_upstream().await;

    let (status, body) = apply(
        &harness,
        "McpUpstream",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "McpUpstream",
            "metadata": {
                "name": "echo", "namespace": "default",
                "labels": {"team": "platform"}, "x-owner": "platform"
            },
            "spec": {"url": upstream, "tools": ["initialize", "echo_tool"]}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Labels and x- extensions round-trip through the API and export.
    assert_eq!(body["metadata"]["x-owner"], "platform");
    let (status, exported) = send(
        &harness.router,
        request("GET", "/v1/export", Some(&harness.admin), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let exported_upstream = exported["manifests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|manifest| manifest["kind"] == "McpUpstream")
        .expect("exported McpUpstream");
    assert_eq!(exported_upstream["metadata"]["x-owner"], "platform");
    assert_eq!(exported_upstream["metadata"]["labels"]["team"], "platform");

    let rpc = |method: &str| json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": {}});

    // Admin: allowed by role and forwarded to the fake upstream.
    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp/proxy/echo",
            Some(&harness.admin),
            rpc("initialize"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["echo"], "initialize");

    // The per-upstream tool allowlist is a hard gate, even for admin.
    let (status, _) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp/proxy/echo",
            Some(&harness.admin),
            rpc("tools/list"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // `tools/call` is keyed by the tool name, not by the method.
    let tool_call = |name: &str| json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name}});
    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp/proxy/echo",
            Some(&harness.admin),
            tool_call("echo_tool"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["echo"], "tools/call");
    let (status, _) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp/proxy/echo",
            Some(&harness.admin),
            tool_call("forbidden_tool"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Missing and disabled upstreams are 404; an unreachable one is 502.
    let (status, _) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp/proxy/missing",
            Some(&harness.admin),
            rpc("initialize"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    apply(
        &harness,
        "McpUpstream",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "McpUpstream",
            "metadata": {"name": "off", "namespace": "default"},
            "spec": {"url": "http://127.0.0.1:1/mcp", "enabled": false}
        }),
    )
    .await;
    let (status, _) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp/proxy/off",
            Some(&harness.admin),
            rpc("initialize"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    apply(
        &harness,
        "McpUpstream",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "McpUpstream",
            "metadata": {"name": "dead", "namespace": "default"},
            "spec": {"url": "http://127.0.0.1:1/mcp"}
        }),
    )
    .await;
    let (status, _) = send(
        &harness.router,
        request(
            "POST",
            "/v1/mcp/proxy/dead",
            Some(&harness.admin),
            rpc("initialize"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);

    // A non-admin consumer without a grant is denied.
    apply(
        &harness,
        "Consumer",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Consumer",
            "metadata": {"name": "proxy-user", "namespace": "default"},
            "spec": {"kind": "service"}
        }),
    )
    .await;
    let user = token_for(&harness, "proxy-user", &["read"]).await;
    let (status, _) = send(
        &harness.router,
        request("POST", "/v1/mcp/proxy/echo", Some(&user), rpc("initialize")),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A grant on mcp/<name> with mcp.call opens exactly that upstream.
    apply(
        &harness,
        "Grant",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Grant",
            "metadata": {"name": "proxy-call", "namespace": "default"},
            "spec": {"consumer": "proxy-user", "resource": "mcp/echo", "actions": ["mcp.call"]}
        }),
    )
    .await;
    let (status, body) = send(
        &harness.router,
        request("POST", "/v1/mcp/proxy/echo", Some(&user), rpc("initialize")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["result"]["echo"], "initialize");

    // The proxy decision is audited, with a trace id and no secret value.
    let (status, audit) = send(
        &harness.router,
        request(
            "GET",
            "/v1/audit?limit=50",
            Some(&harness.admin),
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let proxied = audit["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|record| record["action"] == "mcp.proxy")
        .collect::<Vec<_>>();
    assert!(proxied.iter().any(|record| record["decision"] == "allow"));
    assert!(proxied.iter().any(|record| record["decision"] == "deny"));
    assert!(
        proxied
            .iter()
            .all(|record| record["details"]["trace_id"].is_string())
    );
}

#[tokio::test]
async fn read_tags_are_audited_and_filterable() {
    let harness = setup().await;
    let env_file = harness.dir.path().join(".env");
    std::fs::write(&env_file, "APP__TOKEN=secret-value\n").unwrap();
    apply(
        &harness,
        "Source",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Source",
            "metadata": {"name": "tagged-env", "namespace": "default"},
            "spec": {"type": "env", "files": [env_file.to_string_lossy()], "prefix": "apps"}
        }),
    )
    .await;

    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/read",
            Some(&harness.admin),
            json!({
                "paths": ["apps/app/token"],
                "reason": "deploy",
                "tags": {"team": "platform", "env": "prod"}
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["entries"][0]["value"], "secret-value");

    let (status, body) = send(
        &harness.router,
        request(
            "GET",
            "/v1/audit?tag=team:platform&limit=50",
            Some(&harness.admin),
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let records = body["records"].as_array().unwrap();
    assert!(!records.is_empty());
    assert!(
        records
            .iter()
            .all(|record| { record["details"]["tags"]["team"] == "platform" })
    );
    assert!(!body.to_string().contains("secret-value"));

    let (status, _) = send(
        &harness.router,
        request(
            "GET",
            "/v1/audit?tag=not-a-pair",
            Some(&harness.admin),
            Value::Null,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn sse_replays_events_for_authorized_subscribers() {
    let harness = setup().await;
    apply(
        &harness,
        "Source",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Source",
            "metadata": {"name": "sse-source", "namespace": "default"},
            "spec": {"type": "env", "files": [".env"], "prefix": "apps"}
        }),
    )
    .await;

    let response = harness
        .router
        .clone()
        .oneshot(request(
            "GET",
            "/v1/events",
            Some(&harness.admin),
            Value::Null,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = response.into_body().into_data_stream();
    let chunk = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("event within 2s")
        .expect("stream item")
        .expect("chunk");
    let text = String::from_utf8_lossy(&chunk);
    assert!(text.contains("event:"), "got: {text}");
}

#[tokio::test]
async fn web_fallback_serves_spa_and_assets() {
    let harness = setup().await;
    let web = harness.dir.path().join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<h1>ui</h1>").unwrap();
    for (name, content) in [
        ("app.js", "console.log(1)"),
        ("style.css", "body{}"),
        ("logo.svg", "<svg/>"),
        ("data.json", "{}"),
    ] {
        std::fs::write(web.join(name), content).unwrap();
    }
    for uri in [
        "/",
        "/items/deep/route",
        "/app.js",
        "/style.css",
        "/logo.svg",
        "/data.json",
    ] {
        let (status, _) = send(&harness.router, request("GET", uri, None, Value::Null)).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
}

#[tokio::test]
async fn serve_binds_and_answers_health() {
    use aquifer::config::Config;

    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("serve.db");
    config.security.master_key_file = dir.path().join("serve.key");
    config.server.web_dir = dir.path().join("web");
    let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    config.server.bind = format!("127.0.0.1:{port}");

    let handle = tokio::spawn(async move { aquifer::server::serve(config).await });
    let url = format!("http://127.0.0.1:{port}/healthz");
    let mut ok = false;
    for _ in 0..60 {
        if let Ok(response) = reqwest::get(&url).await
            && response.status().is_success()
        {
            ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    handle.abort();
    assert!(ok, "{url} never became healthy");
}

#[tokio::test]
async fn vaultbird_consumes_the_api_against_vaultwarden() {
    use std::collections::BTreeMap;
    use std::process::Stdio;
    use std::sync::{Arc, Mutex};

    use aquifer::auth;
    use aquifer::config::Config;
    use aquifer::store::Store;
    use common::start_vaultwarden;
    use tokio::io::{AsyncBufReadExt, BufReader};

    let items = Arc::new(Mutex::new(BTreeMap::from([
        (
            "billing/db_password".to_string(),
            "secret-value".to_string(),
        ),
        (
            "billing/api_url".to_string(),
            "https://example.invalid".to_string(),
        ),
    ])));
    let vaultwarden = start_vaultwarden(items.clone()).await;

    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("aquifer.db");
    config.security.master_key_file = dir.path().join("aquifer.key");
    config.server.web_dir = dir.path().join("web");
    config.sources.poll_interval = "1s".into();
    config.events.heartbeat_seconds = 1;
    config.auth.bootstrap_admin = false;
    let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    config.server.bind = format!("127.0.0.1:{port}");

    let token = {
        let store = Store::open(&config.database.path).unwrap();
        store
            .resource_upsert(
                "Source",
                "default",
                "vw",
                &json!({"type": "vaultwarden", "endpoint": vaultwarden, "prefix": "apps"}),
            )
            .unwrap();
        store
            .resource_upsert(
                "Consumer",
                "default",
                "vaultbird",
                &json!({"kind": "service"}),
            )
            .unwrap();
        store
            .resource_upsert(
                "Grant",
                "default",
                "reader",
                &json!({"consumer": "vaultbird", "resource": "apps/billing", "actions": ["read", "watch"]}),
            )
            .unwrap();
        store
            .resource_upsert(
                "Flag",
                "default",
                "new-billing-ui",
                &json!({
                    "type": "boolean", "default": false, "enabled": true,
                    "rules": [{"when": {"consumer_kind": "service"}, "value": true}]
                }),
            )
            .unwrap();
        auth::issue_token(
            &store,
            "vaultbird",
            "default",
            "pat",
            &["read".to_string()],
            None,
        )
        .unwrap()
        .token
    };

    let server = tokio::spawn({
        let config = config.clone();
        async move { aquifer::server::serve(config).await }
    });
    let health = format!("http://127.0.0.1:{port}/healthz");
    let mut up = false;
    for _ in 0..80 {
        if let Ok(response) = reqwest::get(&health).await
            && response.status().is_success()
        {
            up = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(up, "server did not start");

    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_vaultbird"))
        .args([
            "--server",
            &format!("http://127.0.0.1:{port}"),
            "--token",
            &token,
            "--consumer",
            "vaultbird",
            "--path",
            "apps/billing/db_password",
            "--flag",
            "new-billing-ui",
            "--events",
            "1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    // Wait until the SSE subscription is live, then change the Vaultwarden data.
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    loop {
        line.clear();
        if stderr.read_line(&mut line).await.unwrap() == 0 {
            break;
        }
        if line.contains("watching") {
            break;
        }
    }
    drop(stderr);
    items
        .lock()
        .unwrap()
        .insert("billing/new_key".into(), "new-value".into());

    let output = child.wait_with_output().await.unwrap();
    server.abort();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(summary["ok"], true, "{summary}");
    for check in [
        "whoami", "bundle", "read", "policy", "flag", "audit", "mcp", "events",
    ] {
        assert_eq!(summary["checks"][check], true, "{check}: {summary}");
    }
    // The client never echoes values.
    assert!(!String::from_utf8_lossy(&output.stdout).contains("secret-value"));
}

#[tokio::test]
async fn protocol_matrix_restricts_consumers_sources_and_websocket() {
    use std::time::Duration;

    use aquifer::auth;
    use aquifer::config::Config;
    use aquifer::store::Store;
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message as WsMessage;

    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("protocols.db");
    config.security.master_key_file = dir.path().join("protocols.key");
    config.server.web_dir = dir.path().join("web");
    config.auth.bootstrap_admin = false;
    config.sources.poll_interval = "1s".into();
    config.events.heartbeat_seconds = 1;
    let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    config.server.bind = format!("127.0.0.1:{port}");

    let env_file = dir.path().join(".env");
    std::fs::write(&env_file, "APP__TOKEN=secret-value\n").unwrap();

    let (sse_token, ws_token, admin_token) = {
        let store = Store::open(&config.database.path).unwrap();
        let issue = |consumer: &str, scopes: &[&str]| {
            let scopes: Vec<String> = scopes.iter().map(|s| s.to_string()).collect();
            auth::issue_token(&store, consumer, "default", "pat", &scopes, None)
                .unwrap()
                .token
        };
        store
            .resource_upsert(
                "Consumer",
                "default",
                "admin",
                &json!({"kind": "human", "roles": ["admin"]}),
            )
            .unwrap();
        store
            .resource_upsert(
                "Consumer",
                "default",
                "sse-only",
                &json!({"kind": "service", "protocols": ["sse"]}),
            )
            .unwrap();
        store
            .resource_upsert(
                "Consumer",
                "default",
                "ws-only",
                &json!({"kind": "service", "protocols": ["websocket"]}),
            )
            .unwrap();
        store
            .resource_upsert("Consumer", "default", "reader", &json!({"kind": "service"}))
            .unwrap();
        store
            .resource_upsert(
                "Source",
                "default",
                "fed-source",
                &json!({
                    "type": "env",
                    "files": [env_file.to_string_lossy()],
                    "prefix": "apps",
                    "protocols": ["federation"]
                }),
            )
            .unwrap();
        store
            .resource_upsert(
                "Policy",
                "default",
                "sse-only",
                &json!({
                    "effect": "permit", "action": ["read"], "resource": {"path": "apps"},
                    "conditions": [{"type": "protocol", "protocols": ["sse"]}]
                }),
            )
            .unwrap();
        (
            issue("sse-only", &["read"]),
            issue("ws-only", &["read"]),
            issue("admin", &["admin", "read", "write"]),
        )
    };

    let server = tokio::spawn({
        let config = config.clone();
        async move { aquifer::server::serve(config).await }
    });
    let base = format!("http://127.0.0.1:{port}");
    let mut up = false;
    for _ in 0..80 {
        if let Ok(response) = reqwest::get(format!("{base}/healthz")).await
            && response.status().is_success()
        {
            up = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(up, "server did not start");
    let client = reqwest::Client::new();

    // A consumer limited to SSE can stream events but cannot open /v1/ws.
    let sse_status = client
        .get(format!("{base}/v1/events"))
        .bearer_auth(&sse_token)
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(sse_status, StatusCode::OK);
    let ws_url = format!("ws://127.0.0.1:{port}/v1/ws");
    let upgrade = |protocols: String, query: &str| {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let url = format!("{ws_url}{query}");
        let mut request = url.as_str().into_client_request().unwrap();
        request.headers_mut().insert(
            "sec-websocket-protocol",
            http::HeaderValue::from_str(&protocols).unwrap(),
        );
        request
    };
    let result =
        tokio_tungstenite::connect_async(upgrade(format!("aquifer.v1, bearer.{sse_token}"), ""))
            .await;
    match result {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "body: {}",
                String::from_utf8_lossy(response.body().as_deref().unwrap_or_default())
            );
        }
        Err(err) => panic!("expected HTTP 403, got {err:?}"),
        Ok(_) => panic!("sse-only consumer must not upgrade to websocket"),
    }

    // The inverse: a WebSocket-only consumer is refused on SSE but can upgrade,
    // ping/pong and change its subscription filter.
    let events_status = client
        .get(format!("{base}/v1/events"))
        .bearer_auth(&ws_token)
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(events_status, StatusCode::FORBIDDEN);
    let (mut socket, response) =
        tokio_tungstenite::connect_async(upgrade(format!("aquifer.v1, bearer.{ws_token}"), ""))
            .await
            .expect("websocket upgrade");
    assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);
    assert_eq!(
        response
            .headers()
            .get("sec-websocket-protocol")
            .and_then(|value| value.to_str().ok()),
        Some("aquifer.v1")
    );
    socket
        .send(WsMessage::Text(r#"{"type":"ping"}"#.into()))
        .await
        .unwrap();
    socket
        .send(WsMessage::Text(
            r#"{"type":"subscribe","prefix":"apps","kinds":["item.changed"]}"#.into(),
        ))
        .await
        .unwrap();
    let mut saw_pong = false;
    let mut saw_subscribed = false;
    for _ in 0..20 {
        let message = tokio::time::timeout(
            Duration::from_secs(2),
            futures_util::StreamExt::next(&mut socket),
        )
        .await
        .expect("frame within 2s")
        .expect("frame")
        .expect("ok frame");
        if let WsMessage::Text(text) = message {
            let value: Value = serde_json::from_str(text.as_str()).unwrap();
            match value["type"].as_str() {
                Some("pong") => saw_pong = true,
                Some("subscribed") => {
                    assert_eq!(value["prefix"], "apps");
                    saw_subscribed = true;
                }
                _ => {}
            }
            if saw_pong && saw_subscribed {
                break;
            }
        }
    }
    assert!(saw_pong, "expected a pong frame");
    assert!(saw_subscribed, "expected a subscribed frame");
    socket.close(None).await.unwrap();

    // The token is only read from the subprotocol, never the query string.
    let result = tokio_tungstenite::connect_async(upgrade(
        "aquifer.v1".into(),
        &format!("?token={sse_token}"),
    ))
    .await;
    match result {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
        Err(err) => panic!("expected HTTP 401, got {err:?}"),
        Ok(_) => panic!("a query-string token must not authenticate"),
    }

    // A source limited to federation denies HTTP reads per path.
    let body: Value = client
        .post(format!("{base}/v1/read"))
        .bearer_auth(&admin_token)
        .json(&json!({"paths": ["apps/app/token"]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(body["entries"][0]["allowed"], false, "{body}");
    assert!(
        body["entries"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("protocol"),
        "{body}"
    );

    // `/v1/policy/check` feeds the requested protocol into the condition.
    async fn check(client: &reqwest::Client, base: &str, token: &str, protocol: &str) -> Value {
        client
            .post(format!("{base}/v1/policy/check"))
            .bearer_auth(token)
            .json(&json!({
                "consumer": "reader", "action": "read", "path": "apps/x", "protocol": protocol
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }
    assert_eq!(
        check(&client, &base, &admin_token, "http").await["decision"]["allowed"],
        false
    );
    assert_eq!(
        check(&client, &base, &admin_token, "sse").await["decision"]["allowed"],
        true
    );

    server.abort();
}
