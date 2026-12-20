//! Authorization bypass matrix: every case goes through the real router.

mod common;

use axum::http::StatusCode;
use common::{apply, request, send, setup, token_for};
use serde_json::{Value, json};

#[tokio::test]
async fn authorization_bypass_matrix() {
    let harness = setup().await;
    let env_file = harness.dir.path().join(".env");
    std::fs::write(
        &env_file,
        "ALLOWED__ONE=a\nALLOWED_EVIL__ONE=b\nOTHER__ONE=c\n",
    )
    .unwrap();

    apply(
        &harness,
        "Source",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Source",
            "metadata": {"name": "env", "namespace": "default"},
            "spec": {"type": "env", "files": [env_file.to_string_lossy()], "prefix": "secrets"}
        }),
    )
    .await;
    for name in ["reader", "nobody"] {
        apply(
            &harness,
            "Consumer",
            json!({
                "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Consumer",
                "metadata": {"name": name, "namespace": "default"},
                "spec": {"kind": "service"}
            }),
        )
        .await;
    }
    apply(
        &harness,
        "Grant",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Grant",
            "metadata": {"name": "reader", "namespace": "default"},
            "spec": {"consumer": "reader", "resource": "secrets/allowed", "actions": ["read"]}
        }),
    )
    .await;

    let reader = token_for(&harness, "reader", &["read"]).await;
    let nobody = token_for(&harness, "nobody", &["read"]).await;

    let cases = [
        (
            "granted prefix",
            reader.as_str(),
            "secrets/allowed/one",
            true,
        ),
        (
            "sibling escape",
            reader.as_str(),
            "secrets/allowed_evil/one",
            false,
        ),
        ("other prefix", reader.as_str(), "secrets/other/one", false),
        ("no grant", nobody.as_str(), "secrets/allowed/one", false),
        (
            "admin bypass",
            harness.admin.as_str(),
            "secrets/other/one",
            true,
        ),
    ];
    for (name, token, path, expected) in cases {
        let (status, body) = send(
            &harness.router,
            request("POST", "/v1/read", Some(token), json!({"paths": [path]})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{name}");
        assert_eq!(body["entries"][0]["allowed"], expected, "{name}: {body}");
    }

    // An explicit deny overrides the grant for the caller's IP.
    apply(
        &harness,
        "Policy",
        json!({
            "apiVersion": "rodvieirasilva.github.io/aquifer/v1", "kind": "Policy",
            "metadata": {"name": "deny-local", "namespace": "default"},
            "spec": {
                "effect": "deny", "action": ["read"], "resource": {"path": "secrets/allowed/*"},
                "conditions": [{"type": "source_ip_cidr", "cidrs": ["127.0.0.0/8"]}],
                "enabled": true
            }
        }),
    )
    .await;
    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/read",
            Some(&reader),
            json!({"paths": ["secrets/allowed/one"]}),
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

    // Expired and revoked tokens are rejected before any policy runs.
    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/auth/token",
            Some(&harness.admin),
            json!({"consumer": "reader", "scopes": ["read"], "ttl": "0s"}),
        ),
    )
    .await;
    let expired = body["token"].as_str().unwrap().to_string();
    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/auth/whoami", Some(&expired), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (_, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/auth/token",
            Some(&harness.admin),
            json!({"consumer": "reader", "scopes": ["read"]}),
        ),
    )
    .await;
    let revoked = body["token"].as_str().unwrap().to_string();
    let prefix = body["credential"]["prefix"].as_str().unwrap().to_string();
    send(
        &harness.router,
        request(
            "DELETE",
            &format!("/v1/auth/tokens/{prefix}"),
            Some(&harness.admin),
            Value::Null,
        ),
    )
    .await;
    let (status, _) = send(
        &harness.router,
        request("GET", "/v1/auth/whoami", Some(&revoked), Value::Null),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
