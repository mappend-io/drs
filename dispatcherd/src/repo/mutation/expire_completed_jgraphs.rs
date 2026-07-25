use crate::AppError;
use crate::api::object::JgraphState;
use chrono::Utc;
use deadpool_postgres::GenericClient;

pub async fn expire_completed_jgraphs(
    db: &impl GenericClient,
    max_age: chrono::Duration,
) -> Result<u64, AppError> {
    let now = Utc::now();
    let cutoff = now - max_age;
    let limit = 1000_i64;

    let stmt = db
        .prepare_cached(
            "DELETE FROM jgraph
              WHERE id IN (
                  SELECT id FROM jgraph
                   WHERE state IN ($1, $2)
                     AND completed_at IS NOT NULL
                     AND completed_at < $3
                   ORDER BY completed_at ASC
                   LIMIT $4
              )",
        )
        .await?;

    let deleted = db
        .execute(
            &stmt,
            &[
                &JgraphState::Succeeded,
                &JgraphState::Failed,
                &cutoff,
                &limit,
            ],
        )
        .await?;

    Ok(deleted)
}
