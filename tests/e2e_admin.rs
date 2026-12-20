//! Broader API surface: ops, declarative admin, decisions, MCP, SSE.

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::{apply, request, send, setup, token_for};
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
