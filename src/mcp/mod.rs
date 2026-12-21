//! MCP server: stdio for local agents, Streamable HTTP at `/v1/mcp`.

pub mod resources;
pub mod tokens;
pub mod tools;

use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::config::Config;
use crate::error::AppResult;
use crate::policy::Principal;
use crate::server::auth::{principal_for_consumer, principal_from_auth};
use crate::server::state::AppState;

pub async fn run_stdio(config: Config) -> anyhow::Result<()> {
    let (state, _) = AppState::new(config)?;
    let consumer = std::env::var("AQUIFER_MCP_CONSUMER").unwrap_or_else(|_| "admin".into());
    let namespace = std::env::var("AQUIFER_MCP_NAMESPACE").unwrap_or_else(|_| "default".into());
    let principal = principal_for_consumer(&state.store, &namespace, &consumer)?;
    let consumer_resource = state
        .store
        .resource_get("Consumer", &namespace, &consumer)?
        .ok_or_else(|| anyhow::anyhow!("consumer {namespace}/{consumer} not found"))?;
    let consumer_spec: crate::domain::manifest::ConsumerSpec =
        serde_json::from_value(consumer_resource.spec).unwrap_or_default();
    if !crate::protocols::allowed(
        &state.config.protocols.enabled,
        &consumer_spec.protocols,
        "mcp-stdio",
    ) {
        anyhow::bail!("consumer '{consumer}' is not allowed to use protocol 'mcp-stdio'");
    }

    let mut reader = tokio::io::BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();
    let mut line = String::new();
    loop {
        line.clear();
        let read = tokio::io::AsyncBufReadExt::read_line(&mut reader, &mut line).await?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(trimmed) {
            Ok(request) => request,
            Err(err) => {
                write_response(&mut stdout, json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": err.to_string()}})).await?;
                continue;
            }
        };
        if let Some(response) = handle(&state, &principal, "mcp-stdio", request).await {
            write_response(&mut stdout, response).await?;
        }
    }
    Ok(())
}

pub async fn handle_http(state: &AppState, auth: &AuthContext, request: Value) -> Option<Value> {
    handle(state, &principal_from_auth(auth), "mcp-http", request).await
}

async fn write_response(stdout: &mut tokio::io::Stdout, value: Value) -> anyhow::Result<()> {
    use tokio::io::AsyncWriteExt;
    let line = serde_json::to_string(&value)?;
    stdout.write_all(line.as_bytes()).await?;
    stdout.write_all(b"\n").await?;
    stdout.flush().await?;
    Ok(())
}

pub async fn handle(
    state: &AppState,
    principal: &Principal,
    protocol: &str,
    request: Value,
) -> Option<Value> {
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    match method {
        "initialize" => Some(ok(
            id,
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "aquifer", "version": env!("CARGO_PKG_VERSION")},
            }),
        )),
        "notifications/initialized" => None,
        "ping" => Some(ok(id, json!({}))),
        "tools/list" => Some(ok(id, json!({"tools": tools::definitions()}))),
        "tools/call" => {
            let name = request
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let arguments = request
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or(json!({}));
            match tools::call(state, principal, protocol, name, arguments).await {
                Ok(value) => Some(ok(
                    id,
                    json!({
                        "content": [{"type": "text", "text": value.to_string()}],
                        "structuredContent": value,
                    }),
                )),
                Err(err) => Some(ok(
                    id,
                    json!({
                        "content": [{"type": "text", "text": err.to_string()}],
                        "isError": true,
                    }),
                )),
            }
        }
        _ => Some(json!({
            "jsonrpc": "2.0", "id": id,
            "error": {"code": -32601, "message": format!("method not found: {method}")}
        })),
    }
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

#[allow(dead_code)]
fn _result_is_app_result() -> AppResult<()> {
    Ok(())
}
