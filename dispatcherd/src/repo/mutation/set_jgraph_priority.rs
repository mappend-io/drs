use crate::AppError;
use crate::api::object::JgraphState;
use crate::repo::DbExt;
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub async fn set_jgraph_priority(
    db: &impl GenericClient,
    id: Uuid,
    priority: i64,
) -> Result<(), AppError> {
    // Update the jgraph priority unless it's terminal
    let affected = db
        .execute_cached(
            "UPDATE jgraph
                SET priority = $1
              WHERE id = $2
                AND state NOT IN ($3, $4)",
            &[
                &priority,
                &id,
                &JgraphState::Failed,
                &JgraphState::Succeeded,
            ],
        )
        .await?;

    if affected == 0 {
        return Err(AppError::InvalidState);
    }

    // Update any in-queue ready jobs, as we denormalized priority there
    db.execute_cached(
        "UPDATE ready_job SET priority = $1 WHERE jgraph_id = $2",
        &[&priority, &id],
    )
    .await?;

    Ok(())
}
