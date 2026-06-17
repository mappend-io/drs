use crate::{AppError, AppState, repo};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;

pub async fn delete_jgraph(
    State(app_state): State<AppState>,
    Path(jgraph_id): Path<uuid::Uuid>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let deleted = repo::mutation::destroy_jgraph(&tx, jgraph_id).await?;
    if !deleted {
        tx.rollback().await?;
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
