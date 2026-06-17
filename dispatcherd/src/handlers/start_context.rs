use crate::{AppError, AppState, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn start_context(
    State(app_state): State<AppState>,
    Path(context): Path<String>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;

    let jgraphs = repo::query::get_jgraphs_with_context(&tx, &context).await?;
    let mut affected_ids = vec![];
    for jgraph in &jgraphs {
        match repo::mutation::start_jgraph(&tx, jgraph.id).await {
            Ok(_) => affected_ids.push(jgraph.id),
            Err(_) => {}
        }
    }

    tx.commit().await?;

    Ok(Json(affected_ids).into_response())
}
