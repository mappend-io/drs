use crate::{AppError, AppState, api, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn pause_jgraph(
    State(app_state): State<AppState>,
    Path(jgraph_id): Path<uuid::Uuid>,
    Json(req): Json<api::input::JgraphPause>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;

    repo::mutation::pause_jgraph(&tx, jgraph_id, req.immediate).await?;

    let jgraph = repo::query::get_jgraph(&tx, jgraph_id)
        .await?
        .ok_or(AppError::NotFound)?;

    tx.commit().await?;

    Ok(Json(jgraph).into_response())
}
