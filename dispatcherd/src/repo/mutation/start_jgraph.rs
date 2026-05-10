use crate::AppError;
use crate::api::object::{JgraphState, JobState};
use crate::repo::DbExt;
use chrono::Utc;
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub async fn start_jgraph(db: &impl GenericClient, id: Uuid) -> Result<(), AppError> {
    let now = Utc::now();

    // Jgraph is now running
    let startable = db
        .execute_cached(
            "UPDATE jgraph SET state = $1 WHERE id = $2 AND state IN ($3, $4)",
            &[
                &JgraphState::Running,
                &id,
                &JgraphState::Pausing,
                &JgraphState::Paused,
            ],
        )
        .await?;

    // Early out unless the jgraph is in a startable state
    if startable != 1 {
        return Err(AppError::InvalidState);
    }

    // Add ready jobs to the queue
    let ready_jobs = db.execute_cached(
        "INSERT INTO ready_job
                (job_id, jgraph_id,   priority,   queued_at,  image,   bin,   split,   max_memory_mb,        max_runtime_m)
         SELECT  j.id,   j.jgraph_id, g.priority, $1,         j.image, j.bin, j.split, j.next_max_memory_mb, j.next_max_runtime_m
           FROM job j
           JOIN jgraph g ON g.id = j.jgraph_id
          WHERE j.jgraph_id = $2
            AND j.state = $3",
        &[&now, &id, &JobState::Ready]).await?;

    tracing::trace!("Started jgraph {} enqueued {} ready jobs", id, ready_jobs);

    Ok(())
}
