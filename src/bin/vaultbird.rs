//! Vaultbird: an example Aquifer client.
//!
//! It exercises the consumer-facing API end to end: identity, bundle, read,
//! policy check, flag evaluation, audit, MCP tools and the SSE stream. It
//! prints a JSON summary with booleans only - never a secret value.

use std::time::Duration;

use anyhow::{Context as _, bail};
use clap::Parser;
use serde_json::{Value, json};
use tokio_stream::StreamExt;

#[derive(Debug, Parser)]
#[command(name = "vaultbird", about = "Example Aquifer client")]
struct Args {
    #[arg(long, env = "AQUIFER_SERVER", default_value = "http://127.0.0.1:8766")]
    server: String,
    #[arg(long, env = "AQUIFER_TOKEN")]
    token: String,
    #[arg(long, default_value = "vaultbird")]
    consumer: String,
    /// A secret/config path to read and check.
    #[arg(long)]
    path: Option<String>,
    /// Path prefix for the bundle.
    #[arg(long, default_value = "apps")]
    prefix: String,
    /// A flag to evaluate.
    #[arg(long)]
    flag: Option<String>,
    /// How many SSE events to wait for.
    #[arg(long, default_value_t = 1)]
    events: usize,
    #[arg(long, default_value_t = 10)]
    timeout_seconds: u64,
}

#[derive(Clone, Copy)]
enum Method {
    Get,
    Post,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;
    let mut checks = serde_json::Map::new();

    let whoami = call(&client, &args, Method::Get, "/v1/auth/whoami", None).await?;
    checks.insert("whoami".into(), json!(whoami["consumer"] == args.consumer));

    if let Some(path) = &args.path {
        let bundle = call(
            &client,
            &args,
            Method::Get,
            &format!("/v1/bundle?prefix={}&limit=50", args.prefix),
            None,
        )
        .await?;
        let entries = bundle["entries"].as_array().cloned().unwrap_or_default();
        checks.insert(
            "bundle".into(),
            json!(!entries.is_empty() && entries.iter().all(|entry| entry["path"].is_string())),
        );

        let read = call(
            &client,
            &args,
            Method::Post,
            "/v1/read",
            Some(json!({"paths": [path], "reason": "vaultbird e2e"})),
        )
        .await?;
        checks.insert(
            "read".into(),
            json!(read["entries"][0]["allowed"] == true && read["entries"][0]["value"].is_string()),
        );

        let decision = call(
            &client,
            &args,
            Method::Post,
            "/v1/policy/check",
            Some(json!({"action": "read", "path": path})),
        )
        .await?;
        checks.insert(
            "policy".into(),
            json!(decision["decision"]["allowed"] == true),
        );
    }

    if let Some(flag) = &args.flag {
        let evaluation = call(
            &client,
            &args,
            Method::Post,
            "/v1/flags/evaluate",
            Some(json!({
                "flag": flag,
                "context": {"consumer": args.consumer, "kind": "service"}
            })),
        )
        .await?;
        checks.insert(
            "flag".into(),
            json!(evaluation["evaluations"][0]["value"].is_boolean()),
        );
    }

    let audit = call(&client, &args, Method::Get, "/v1/audit?limit=5", None).await?;
    checks.insert(
        "audit".into(),
        json!(
            !audit["records"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .is_empty()
        ),
    );

    let mcp = call(
        &client,
        &args,
        Method::Post,
        "/v1/mcp",
        Some(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})),
    )
    .await?;
    checks.insert(
        "mcp".into(),
        json!(
            mcp["result"]["tools"]
                .as_array()
                .map(|tools| tools.len() >= 5)
                .unwrap_or(false)
        ),
    );

    let watched = watch(&client, &args).await?;
    checks.insert("events".into(), json!(watched >= args.events));

    let ok = checks.values().all(|value| value == &Value::Bool(true));
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "consumer": args.consumer,
            "ok": ok,
            "events": watched,
            "checks": checks,
        }))?
    );
    if !ok {
        std::process::exit(1);
    }
    Ok(())
}

async fn call(
    client: &reqwest::Client,
    args: &Args,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> anyhow::Result<Value> {
    let url = format!("{}{}", args.server.trim_end_matches('/'), path);
    let request = match method {
        Method::Get => client.get(&url),
        Method::Post => client.post(&url),
    }
    .bearer_auth(&args.token);
    let request = match body {
        Some(body) => request.json(&body),
        None => request,
    };
    let response = request.send().await.with_context(|| url.clone())?;
    let status = response.status();
    let value: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        bail!("{url}: HTTP {status}: {value}");
    }
    Ok(value)
}

async fn watch(client: &reqwest::Client, args: &Args) -> anyhow::Result<usize> {
    let url = format!("{}/v1/events", args.server.trim_end_matches('/'));
    let response = client
        .get(&url)
        .bearer_auth(&args.token)
        .header("accept", "text/event-stream")
        .send()
        .await?;
    if !response.status().is_success() {
        bail!("{url}: HTTP {}", response.status());
    }
    // Handshake for supervisors and tests: we are subscribed now.
    eprintln!("vaultbird: watching");
    let mut stream = response.bytes_stream();
    let mut buffer = String::new();
    let mut count = 0;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(args.timeout_seconds);
    while count < args.events {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let chunk = match tokio::time::timeout(remaining, stream.next()).await {
            Ok(Some(chunk)) => chunk?,
            _ => break,
        };
        buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(index) = buffer.find("\n\n") {
            let frame: String = buffer.drain(..index + 2).collect();
            if frame
                .lines()
                .any(|line| line.starts_with("event:") && !line.contains("heartbeat"))
            {
                count += 1;
            }
        }
    }
    Ok(count)
}
