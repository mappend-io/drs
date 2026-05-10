use crate::{AppError, AppState, api};
use axum::extract::{Json, State};
use axum::response::IntoResponse;

pub async fn take_job(
    State(app_state): State<AppState>,
    Json(input): Json<api::input::JobTake>,
    // TODO: Make these signatures return Result<api_types::..Response, AppERror>
    // instead, which means updating idempotency response helper to be generic
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;

    let object = crate::repo::mutation::take_ready_job(&tx, &input).await?;

    tx.commit().await?;

    Ok(Json(object).into_response())
}
