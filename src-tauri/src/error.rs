use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retryable,
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("NOT_FOUND", message, false)
    }

    pub fn db(message: impl Into<String>) -> Self {
        Self::new("DB_ERROR", message, false)
    }

    pub fn network(message: impl Into<String>, retryable: bool) -> Self {
        Self::new("NETWORK_ERROR", message, retryable)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new("IO_ERROR", message, false)
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new("INVALID_INPUT", message, false)
    }
}

#[derive(Debug, Error)]
pub enum InternalError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("sync error: {0}")]
    Sync(String),
}

impl From<InternalError> for AppError {
    fn from(err: InternalError) -> Self {
        match err {
            InternalError::NotFound(msg) => AppError::not_found(msg),
            InternalError::Database(e) => AppError::db(e.to_string()),
            InternalError::Http(e) => AppError::network(e.to_string(), e.is_timeout() || e.is_connect()),
            InternalError::Io(e) => AppError::io(e.to_string()),
            InternalError::Json(e) => AppError::new("PARSE_ERROR", e.to_string(), false),
            InternalError::InvalidInput(msg) => AppError::invalid_input(msg),
            InternalError::Sync(msg) => AppError::new("SYNC_ERROR", msg, true),
        }
    }
}
