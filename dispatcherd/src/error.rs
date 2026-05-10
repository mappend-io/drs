use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Not found")]
    NotFound,
    #[error("Already exists")]
    AlreadyExists,
    #[error("Invalid state")]
    InvalidState,
    #[error("{0}")]
    Other(String),
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    InternalError(String),
    #[error("Database error: {0}")]
    Db(#[from] tokio_postgres::Error),
    #[error("Database pool error: {0}")]
    Pool(#[from] deadpool_postgres::PoolError),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Template error: {0}")]
    Template(#[from] askama::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match &self {
            //tracing::error!(error = ?e, "Repo error");
            AppError::Db(msg) => {
                tracing::error!(error = ?msg, "Db error");
                (StatusCode::BAD_REQUEST, "Db error".into())
            }
            AppError::Pool(msg) => {
                tracing::error!(error = ?msg, "Pool error");
                (StatusCode::BAD_REQUEST, "Pool error".into())
            }
            AppError::NotFound => (StatusCode::NOT_FOUND, "Not found".to_string()),
            AppError::AlreadyExists => (StatusCode::CONFLICT, "Already exists".to_string()),
            AppError::InvalidState => (StatusCode::BAD_REQUEST, "Invalid state".to_string()),
            AppError::Other(msg) => (StatusCode::INTERNAL_SERVER_ERROR, msg.clone()),
            AppError::BadRequest(msg) => {
                tracing::error!(error = msg, "Bad request");
                (StatusCode::BAD_REQUEST, msg.clone())
            }
            AppError::InternalError(msg) => {
                tracing::error!(error = msg, "Internal error");
                (StatusCode::INTERNAL_SERVER_ERROR, msg.clone())
            }
            AppError::Serialization(msg) => {
                tracing::error!(error = ?msg, "Serialization error");
                (StatusCode::BAD_REQUEST, "Serialization error".into())
            }
            AppError::Template(msg) => {
                tracing::error!(error = ?msg, "Template error");
                (StatusCode::BAD_REQUEST, "Template error".into())
            }
        };
        (status, message).into_response()
    }
}
