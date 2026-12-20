//! Audit log query endpoint.

use axum::extract::{Query, State};
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::error::AppResult;
use crate::server::state::AppState;

#[derive(Debug, Deserialize, Default)]
pub struct AuditQuery {
    pub consumer: Option<String>,
    pub decision: Option<String>,
    pub limit: Option<usize>,
    pub after_seq: Option<i64>,
}

pub async fn list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<AuditQuery>,
) -> AppResult<Json<Value>> {
    let consumer = if auth.is_admin() {
        query.consumer
    } else {
        Some(auth.consumer.clone())
    };
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let records = state.store.audit_list(
        consumer.as_deref(),
        query.decision.as_deref(),
        limit,
        query.after_seq,
    )?;
    Ok(Json(json!({"records": records})))
}
