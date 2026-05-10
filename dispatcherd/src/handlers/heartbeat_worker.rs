use crate::{AppError, AppState, api};
use axum::extract::{Json, State};
use axum::response::IntoResponse;

pub async fn heartbeat_worker(
    State(app_state): State<AppState>,
    Json(req): Json<api::input::WorkerHeartbeat>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let output = crate::repo::mutation::heartbeat_worker(&tx, &req).await?;
    tx.commit().await?;

    Ok(Json(api::output::WorkerHeartbeat {
        canceled_running_job_ids: output.canceled_running_job_ids,
    })
    .into_response())
}
