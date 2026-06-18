use crate::{AppError, AppState, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn pause_context(
    State(app_state): State<AppState>,
    Path(context): Path<String>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;

    // TODO: hard stop
    let immediate = false;

    let jgraphs = repo::query::get_jgraphs_with_context(&tx, &context).await?;
    let mut affected_ids = vec![];
    for jgraph in &jgraphs {
        if repo::mutation::pause_jgraph(&tx, jgraph.id, immediate)
            .await
            .is_ok()
        {
            affected_ids.push(jgraph.id);
        }
    }

    tx.commit().await?;

    Ok(Json(affected_ids).into_response())
}
