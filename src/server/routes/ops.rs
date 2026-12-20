//! Operational endpoints: health, version, metrics, federation discovery.

use axum::Json;
use axum::extract::State;
use serde_json::{Value, json};

use crate::error::AppError;
use crate::server::state::AppState;

pub async fn healthz() -> &'static str {
    "ok"
}

pub async fn readyz(State(state): State<AppState>) -> Result<&'static str, AppError> {
    state.store.ping()?;
    Ok("ready")
}

pub async fn version() -> Json<Value> {
    Json(json!({
        "name": "aquifer",
        "version": env!("CARGO_PKG_VERSION"),
        "commit": option_env!("AQUIFER_GIT_SHA").unwrap_or("dev"),
        "build_time": option_env!("AQUIFER_BUILD_TIME").unwrap_or("unknown"),
    }))
}

pub async fn metrics(State(state): State<AppState>) -> Result<String, AppError> {
    let uptime = (chrono::Utc::now() - state.started_at).num_seconds().max(0);
    let mut out = String::new();
    out.push_str("# HELP aquifer_uptime_seconds Seconds since the server started.\n");
    out.push_str("# TYPE aquifer_uptime_seconds gauge\n");
    out.push_str(&format!("aquifer_uptime_seconds {uptime}\n"));
    out.push_str("# HELP aquifer_resources Stored resources by kind.\n");
    out.push_str("# TYPE aquifer_resources gauge\n");
    for (kind, count) in state.store.resource_counts()? {
        out.push_str(&format!("aquifer_resources{{kind=\"{kind}\"}} {count}\n"));
    }
    Ok(out)
}

pub async fn well_known(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let instance_id = state.store.setting_get("instance_id")?.unwrap_or_default();
    Ok(Json(json!({
        "name": "aquifer",
        "version": env!("CARGO_PKG_VERSION"),
        "instance_id": instance_id,
        "federation_api": "/v1/federation",
        "auth": ["bearer"],
        "public_url": state.config.server.public_url,
    })))
}
