use crate::AppError;
use crate::api::object::{JgraphState, JobState};
use crate::repo::DbExt;
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub use create_jgraph::*;
pub use expire_completed_jgraphs::*;
pub use expire_old_workers::*;
pub use expire_orphan_jobs::*;
pub use heartbeat_worker::*;
pub use pause_jgraph::*;
pub use return_failed_job::*;
pub use return_successful_job::*;
pub use set_jgraph_priority::*;
pub use start_jgraph::*;
pub use take_ready_job::*;

pub mod create_jgraph;
pub mod expire_completed_jgraphs;
pub mod expire_old_workers;
pub mod expire_orphan_jobs;
pub mod heartbeat_worker;
pub mod pause_jgraph;
pub mod return_failed_job;
pub mod return_successful_job;
pub mod set_jgraph_priority;
pub mod start_jgraph;
pub mod take_ready_job;

pub async fn settle_jgraph_state(
    db: &impl GenericClient,
    jgraph_id: Uuid,
    now: &DateTime<Utc>,
) -> Result<Option<JgraphState>, AppError> {
    // NOTE: This query should early out if jgraph isn't in pausing/failed,
    // skipping the check for running jobs, keeping the hot path down to a
    // couple of index lookups for the jgraph by id and state.
    //
    // In most cases, we actually have the jgraph state already and could pass
    // that in and skip these queries. Maybe do that instead?

    // Running goes to Succeeded if no jobs are running, ready, failed
    let n = db
        .execute_cached(
            "UPDATE jgraph
                SET state = $1, completed_at = $4
              WHERE id = $5
                AND state IN ($2, $3)
                AND NOT EXISTS (
                    SELECT 1 FROM job
                    WHERE jgraph_id = $5
                    AND state IN ($6, $7, $8)
                )",
            &[
                &JgraphState::Succeeded,
                &JgraphState::Running,
                &JgraphState::Pausing,
                &now,
                &jgraph_id,
                &JobState::Blocked,
                &JobState::Ready,
                &JobState::Running,
            ],
        )
        .await?;
    if n > 0 {
        return Ok(Some(JgraphState::Succeeded));
    }

    // Pausing goes to Paused if no jobs are running
    let n = db
        .execute_cached(
            "UPDATE jgraph
                SET state = $1
              WHERE id = $3
                AND state = $2
                AND NOT EXISTS (SELECT 1 FROM running_job WHERE jgraph_id = $3)",
            &[&JgraphState::Paused, &JgraphState::Pausing, &jgraph_id],
        )
        .await?;
    if n > 0 {
        return Ok(Some(JgraphState::Paused));
    }

    // Failing goes to Failed if no jobs are running
    let n = db
        .execute_cached(
            "UPDATE jgraph
                SET state = $1, completed_at = $3
              WHERE id = $4
                AND state = $2
                AND NOT EXISTS (SELECT 1 FROM running_job WHERE jgraph_id = $4)",
            &[
                &JgraphState::Failed,
                &JgraphState::Failing,
                &now,
                &jgraph_id,
            ],
        )
        .await?;
    if n > 0 {
        return Ok(Some(JgraphState::Failed));
    }

    Ok(None)
}

pub async fn destroy_jgraph(db: &impl GenericClient, id: Uuid) -> Result<bool, AppError> {
    let rows = db
        .execute_cached("DELETE FROM jgraph WHERE id = $1", &[&id])
        .await?;
    Ok(rows > 0)
}

pub async fn destroy_context(
    db: &impl GenericClient,
    context: &str,
) -> Result<Vec<Uuid>, AppError> {
    let rows = db
        .query_cached(
            "DELETE FROM jgraph WHERE context = $1 RETURNING id",
            &[&context],
        )
        .await?;
    let ids = rows
        .iter()
        .map(|row| row.try_get("id"))
        .collect::<Result<Vec<Uuid>, _>>()?;
    Ok(ids)
}
