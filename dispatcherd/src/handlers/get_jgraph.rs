use crate::{AppError, AppState, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn get_jgraph(
    State(app_state): State<AppState>,
    Path(id): Path<uuid::Uuid>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let jgraph = repo::query::get_jgraph(&tx, id)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(Json(jgraph).into_response())
}
