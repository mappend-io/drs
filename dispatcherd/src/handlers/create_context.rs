use super::utils::*;
use crate::repo::idempotency::*;
use crate::{AppError, AppState, api};
use axum::extract::{Json, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use uuid::Uuid;

pub async fn create_context(
    State(app_state): State<AppState>,
    Json(input): Json<api::input::ContextCreate>,
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let request_hash = hash_request(&input);
    let ttl = app_state.config.idempotency_expiration;
    let idempotency_key = input.idempotency_token.to_string();

    // TODO: Clean this up, lots of duplication.
    // Maybe a third variant of IdempotencyCheck could be a ball of data we can
    // send into store_idempotency to make the packaging nicer?
    if let Some(result) = check_idempotency(&tx, &idempotency_key, &request_hash).await? {
        return Ok(match result {
            IdempotencyCheck::Conflict => {
                idempotency_outcome_to_response(IdempotencyResult::Conflict)
            }
            IdempotencyCheck::Replay(res) => {
                idempotency_outcome_to_response(IdempotencyResult::Replayed {
                    status: res.status,
                    body: res.body,
                })
            }
        });
    }

    let id = Uuid::now_v7();
    let obj = crate::repo::mutation::create_context(&tx, id, input).await?;
    let status = StatusCode::CREATED;
    let body = serde_json::to_vec(&obj)?;

    store_idempotency(
        &tx,
        &idempotency_key,
        &request_hash,
        status.as_u16() as i32,
        &body,
        chrono::Duration::from_std(ttl).map_err(|_| AppError::InternalError("Bad ttl".into()))?,
    )
    .await?;

    tx.commit().await?;

    Ok((status, body).into_response())
}
