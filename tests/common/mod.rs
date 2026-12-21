//! Shared harness for integration tests.
#![allow(dead_code)]

use std::sync::Arc;

use aquifer::config::Config;
use aquifer::server::routes::router;
use aquifer::server::state::AppState;
use aquifer::store::Store;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

pub struct Harness {
    pub router: Router,
    pub admin: String,
    pub dir: tempfile::TempDir,
}

pub async fn setup() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("aquifer.db");
    config.security.master_key_file = dir.path().join("aquifer.key");
    config.server.web_dir = dir.path().join("web");
    let store = Arc::new(Store::open(&config.database.path).unwrap());
    let (state, token) = AppState::from_store(config, store).unwrap();
    Harness {
        router: router(state),
        admin: token.expect("bootstrap admin token"),
        dir,
    }
}

pub fn request(method: &str, uri: &str, token: Option<&str>, body: Value) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let mut request = builder
        .body(Body::from(if body.is_null() {
            String::new()
        } else {
            body.to_string()
        }))
        .unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(std::net::SocketAddr::from((
            [127, 0, 0, 1],
            4242,
        ))));
    request
}

pub async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).to_string()));
    (status, value)
}

/// Apply one manifest as the admin and return the response.
pub async fn apply(harness: &Harness, kind: &str, manifest: Value) -> (StatusCode, Value) {
    send(
        &harness.router,
        request(
            "POST",
            &format!("/v1/resources/{kind}"),
            Some(&harness.admin),
            manifest,
        ),
    )
    .await
}

pub async fn token_for(harness: &Harness, consumer: &str, scopes: &[&str]) -> String {
    let (status, body) = send(
        &harness.router,
        request(
            "POST",
            "/v1/auth/token",
            Some(&harness.admin),
            serde_json::json!({"consumer": consumer, "scopes": scopes}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "token: {body}");
    body["token"].as_str().unwrap().to_string()
}

/// Start a tiny MCP-shaped JSON-RPC upstream that echoes the method back.
pub async fn start_mcp_upstream() -> String {
    use axum::routing::post;

    async fn echo(axum::Json(body): axum::Json<Value>) -> axum::Json<Value> {
        let id = body.get("id").cloned().unwrap_or(Value::Null);
        let method = body.get("method").and_then(Value::as_str).unwrap_or("");
        axum::Json(serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {"echo": method, "serverInfo": {"name": "fake-upstream"}}
        }))
    }

    let app = axum::Router::new().route("/mcp", post(echo));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}/mcp")
}

/// Start a Vaultwarden-shaped machine API with mutable items.
pub async fn start_vaultwarden(
    items: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, String>>>,
) -> String {
    use axum::extract::State;
    use axum::routing::get;

    #[derive(Clone)]
    struct Fake {
        items: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, String>>>,
    }

    let app = axum::Router::new()
        .route(
            "/items",
            get(|State(fake): State<Fake>| async move {
                let map = fake.items.lock().unwrap();
                let object: serde_json::Map<String, Value> = map
                    .iter()
                    .map(|(key, value)| (key.clone(), Value::String(value.clone())))
                    .collect();
                axum::Json(Value::Object(object))
            }),
        )
        .with_state(Fake { items });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}
