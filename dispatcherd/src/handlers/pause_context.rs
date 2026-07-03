use crate::{AppError, AppState, api, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn pause_context(
    State(app_state): State<AppState>,
    Path(context): Path<String>,
    Json(req): Json<api::input::JgraphPause>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;

    let jgraphs = repo::query::get_jgraphs_with_context(&tx, &context).await?;
    let mut affected_ids = vec![];
    for jgraph in &jgraphs {
        if jgraph.state.terminal() {
            continue;
        }
        if repo::mutation::pause_jgraph(&tx, jgraph.id, req.immediate)
            .await
            .is_ok()
        {
            affected_ids.push(jgraph.id);
        }
    }

    tx.commit().await?;

    Ok(Json(affected_ids).into_response())
}
