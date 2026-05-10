use crate::{AppError, AppState, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn get_context(
    State(app_state): State<AppState>,
    Path(id): Path<uuid::Uuid>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let context = repo::query::get_context(&tx, id)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(Json(context).into_response())
}
