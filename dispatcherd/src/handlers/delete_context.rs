use crate::{AppError, AppState, api, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn delete_context(
    State(app_state): State<AppState>,
    Path(name): Path<String>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let deleted_jgraph_ids = repo::mutation::destroy_context(&tx, &name).await?;
    let res = api::output::ContextDelete { deleted_jgraph_ids };
    tx.commit().await?;
    Ok(Json(res).into_response())
}
