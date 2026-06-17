use crate::{AppError, AppState, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn get_context(
    State(app_state): State<AppState>,
    Path(name): Path<String>,
) -> Result<axum::response::Response, AppError> {
    let db = app_state.db_pool.get().await?;
    let jgraph_ids: Vec<_> = repo::query::get_jgraphs_with_context(&db, &name)
        .await?
        .iter()
        .map(|j| j.id)
        .collect();
    Ok(Json(jgraph_ids).into_response())
}
