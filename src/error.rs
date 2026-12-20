//! Application error type with RFC 9457 Problem Details responses.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid request: {0}")]
    BadRequest(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("unavailable: {0}")]
    Unavailable(String),
    #[error("internal error: {0}")]
    Internal(String),
}

#[derive(Debug, Serialize)]
struct Problem {
    #[serde(rename = "type")]
    kind: String,
    title: &'static str,
    status: u16,
    detail: String,
}

impl AppError {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::NotFound(_) => 4,
            Self::BadRequest(_) => 2,
            Self::Unauthorized(_) | Self::Forbidden(_) => 3,
            Self::Conflict(_) => 5,
            Self::Unavailable(_) => 6,
            Self::Internal(_) => 1,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::BadRequest(_) => "invalid_request",
            Self::Unauthorized(_) => "unauthorized",
            Self::Forbidden(_) => "forbidden",
            Self::Conflict(_) => "conflict",
            Self::Unavailable(_) => "unavailable",
            Self::Internal(_) => "internal",
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        let problem = Problem {
            kind: format!(
                "https://rodvieirasilva.github.io/aquifer/problems/{}",
                self.code()
            ),
            title: status.canonical_reason().unwrap_or("error"),
            status: status.as_u16(),
            detail: self.to_string(),
        };
        let body = axum::Json(problem);
        (status, [("content-type", "application/problem+json")], body).into_response()
    }
}

impl From<anyhow::Error> for AppError {
    fn from(value: anyhow::Error) -> Self {
        Self::Internal(value.to_string())
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Internal(format!("database: {value}"))
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;

    #[test]
    fn every_variant_maps_to_a_status_and_exit_code() {
        let cases = vec![
            (AppError::NotFound("x".into()), StatusCode::NOT_FOUND, 4),
            (AppError::BadRequest("x".into()), StatusCode::BAD_REQUEST, 2),
            (
                AppError::Unauthorized("x".into()),
                StatusCode::UNAUTHORIZED,
                3,
            ),
            (AppError::Forbidden("x".into()), StatusCode::FORBIDDEN, 3),
            (AppError::Conflict("x".into()), StatusCode::CONFLICT, 5),
            (
                AppError::Unavailable("x".into()),
                StatusCode::SERVICE_UNAVAILABLE,
                6,
            ),
            (
                AppError::Internal("x".into()),
                StatusCode::INTERNAL_SERVER_ERROR,
                1,
            ),
        ];
        for (error, status, code) in cases {
            assert_eq!(error.exit_code(), code);
            assert_eq!(error.into_response().status(), status);
        }
    }

    #[test]
    fn conversions_wrap_anyhow_and_sqlite() {
        let anyhow_error: AppError = anyhow::anyhow!("boom").into();
        assert!(matches!(anyhow_error, AppError::Internal(_)));
        let sqlite_error: AppError = rusqlite::Error::QueryReturnedNoRows.into();
        assert!(matches!(sqlite_error, AppError::Internal(_)));
    }
}
