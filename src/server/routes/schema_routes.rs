//! Manifest and per-kind spec schemas, used by the WebUI to render forms.

use axum::Json;
use axum::extract::Path;
use serde_json::Value;

use crate::domain::manifest::ResourceKind;
use crate::error::{AppError, AppResult};

pub async fn manifest() -> Json<Value> {
    Json(crate::schema::manifest_schema())
}

pub async fn spec(Path(kind): Path<String>) -> AppResult<Json<Value>> {
    let kind = ResourceKind::parse(&kind)
        .ok_or_else(|| AppError::BadRequest(format!("unknown kind '{kind}'")))?;
    Ok(Json(crate::schema::kind_spec_schema(kind)))
}
