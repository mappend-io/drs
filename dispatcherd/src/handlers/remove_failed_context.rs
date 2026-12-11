use crate::{AppError, AppState, api, repo};
use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;

/// Remove a context's Failed jgraphs, or up to `limit` of them, and return their labels.
///
/// # Errors
///
/// Returns a bad request if `limit` is below 1, and an error if a database query fails.
pub async fn remove_failed_context(
    State(app_state): State<AppState>,
    Path(context): Path<String>,
    Json(req): Json<api::input::ContextRemoveFailed>,
) -> Result<axum::response::Response, AppError> {
    if req.limit.is_some_and(|limit| limit < 1) {
        return Err(AppError::BadRequest("limit must be at least 1".into()));
    }
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let res = repo::mutation::remove_failed_jgraphs(&tx, &context, req.dry_run, req.limit).await?;
    tx.commit().await?;
    if !req.dry_run && !res.removed.is_empty() {
        // The labels are logged too, so they can be recovered if the response never arrives
        let labels = res
            .removed
            .iter()
            .map(|j| j.label.as_str())
            .collect::<Vec<_>>()
            .join("|");
        tracing::info!(
            "Removed {} failed jgraphs from context {context}: {labels}",
            res.removed.len()
        );
    }
    Ok(Json(res).into_response())
}
