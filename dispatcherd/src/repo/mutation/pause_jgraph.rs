use crate::AppError;
use crate::api;
use crate::repo::DbExt;
use chrono::Utc;
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub async fn pause_jgraph(
    db: &impl GenericClient,
    id: Uuid,
    immediately: bool,
) -> Result<(), AppError> {
    // Get the current jgraph state and lock it
    // TODO: This could probably just be an update on jgraph to set state to pausing
    let current: crate::api::object::JgraphState = db
        .query_opt_cached("SELECT state FROM jgraph WHERE id = $1 FOR UPDATE", &[&id])
        .await?
        .ok_or(AppError::NotFound)?
        .try_get("state")?;

    // Early out unless the jgraph is in a pausable state
    match current {
        api::object::JgraphState::Paused => return Ok(()), // Already paused, no action
        api::object::JgraphState::Pausing | api::object::JgraphState::Running => {} // Good to pause
        _ => return Err(AppError::InvalidState),
    };

    // Always drain the ready queue: immediate or not, no new jobs
    db.execute_cached("DELETE FROM ready_job WHERE jgraph_id = $1", &[&id])
        .await?;

    if immediately {
        // Delete any running jobs right away
        db.execute_cached("DELETE FROM running_job WHERE jgraph_id = $1", &[&id])
            .await?;

        // Put running jobs back to ready
        db.execute_cached(
            "UPDATE job
                SET state = $1
              WHERE jgraph_id = $2
                AND state = $3",
            &[
                &api::object::JobState::Ready,
                &id,
                &api::object::JobState::Running,
            ],
        )
        .await?;
    }

    // Transition the jgraph to pausing
    db.execute_cached(
        "UPDATE jgraph SET state = $1 WHERE id = $2",
        &[&api::object::JgraphState::Pausing, &id],
    )
    .await?;

    super::settle_jgraph_state(db, id, &Utc::now()).await?;

    Ok(())
}
