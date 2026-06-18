use crate::{AppError, AppState, api, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

pub async fn prioritize_context(
    State(app_state): State<AppState>,
    Path(context): Path<String>,
    Json(req): Json<api::input::JgraphPrioritize>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;

    let jgraphs = repo::query::get_jgraphs_with_context(&tx, &context).await?;
    let mut affected_jgraph_ids = vec![];
    for jgraph in &jgraphs {
        if repo::mutation::set_jgraph_priority(&tx, jgraph.id, req.priority)
            .await
            .is_ok()
        {
            affected_jgraph_ids.push(jgraph.id);
        }
    }

    let res = api::output::ContextPrioritize {
        affected_jgraph_ids,
    };

    tx.commit().await?;

    Ok(Json(res).into_response())
}
