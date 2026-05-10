use crate::{AppError, AppState, api};
use axum::extract::{Json, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use uuid::Uuid;

pub async fn prioritize_jgraph(
    State(app_state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(req): Json<api::input::JgraphPrioritize>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    crate::repo::mutation::set_jgraph_priority(&tx, id, req.priority).await?;
    let response = crate::repo::query::get_jgraph(&tx, id).await?;
    let status = StatusCode::OK;
    let body = serde_json::to_vec(&response)?;
    tx.commit().await?;
    Ok((status, body).into_response())
}
