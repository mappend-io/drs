use crate::AppError;
use crate::api::object::JgraphState;
use crate::repo::DbExt;
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub async fn set_jgraph_priority(
    db: &impl GenericClient,
    id: Uuid,
    priority: i64,
) -> Result<i64, AppError> {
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

    Ok(priority)
}

pub async fn bump_jgraph_priority(
    db: &impl GenericClient,
    id: Uuid,
    amount: i64,
) -> Result<i64, AppError> {
    // Lock the row first when we get current value
    let priority: i64 = db
        .query_opt("SELECT priority FROM jgraph WHERE id=$1 FOR UPDATE", &[&id])
        .await?
        .ok_or(AppError::NotFound)?
        .try_get("priority")?;
    Ok(set_jgraph_priority(db, id, priority + amount).await?)
}
