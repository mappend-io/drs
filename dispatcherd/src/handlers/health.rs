use crate::AppError;
use axum::response::IntoResponse;

pub async fn health() -> Result<axum::response::Response, AppError> {
    Ok(axum::http::StatusCode::OK.into_response())
}
