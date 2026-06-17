use crate::{AppError, AppState, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn get_contexts(
    State(app_state): State<AppState>,
) -> Result<axum::response::Response, AppError> {
    let db = app_state.db_pool.get().await?;
    let res = repo::query::get_contexts(&db).await?;
    Ok(Json(res).into_response())
}
