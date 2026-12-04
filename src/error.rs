use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use thiserror::Error;

/// Unified application error hierarchy mapped to structured HTTP responses.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("Workspace not found: {0}")]
    NotFound(String),

    #[error("Invalid input: {0}")]
    Validation(String),

    #[error("CSV parsing failed: {0}")]
    CsvParse(#[from] csv::Error),

    #[error("Storage I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Upstream LLM request error: {0}")]
    Llm(String),
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
    code: &'static str,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            AppError::Validation(_) | AppError::CsvParse(_) => {
                (StatusCode::BAD_REQUEST, "BAD_REQUEST")
            }
            AppError::Llm(_) => (StatusCode::BAD_GATEWAY, "LLM_UPSTREAM_ERROR"),
            AppError::Io(_) | AppError::Serde(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR")
            }
        };

        let body = Json(ErrorBody {
            error: self.to_string(),
            code,
        });
        (status, body).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;
