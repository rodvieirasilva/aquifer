//! Audit log query endpoint.

use axum::extract::{Query, State};
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::error::{AppError, AppResult};
use crate::server::state::AppState;

#[derive(Debug, Deserialize, Default)]
pub struct AuditQuery {
    pub consumer: Option<String>,
    pub decision: Option<String>,
    /// Filter on a tag recorded in `details.tags`, as `key:value`.
    pub tag: Option<String>,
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
    let mut records = state.store.audit_list(
        consumer.as_deref(),
        query.decision.as_deref(),
        limit,
        query.after_seq,
    )?;
    // Tag filtering happens in memory over the fetched page: tags live inside
    // the JSON details column, so a `LIKE` would be fragile and unindexed.
    if let Some(tag) = query.tag.as_deref() {
        let (key, value) = tag
            .split_once(':')
            .ok_or_else(|| AppError::BadRequest("tag filter must be key:value".into()))?;
        records.retain(|record| {
            record
                .entry
                .details
                .get("tags")
                .and_then(|tags| tags.get(key))
                .and_then(Value::as_str)
                == Some(value)
        });
    }
    Ok(Json(json!({"records": records})))
}
