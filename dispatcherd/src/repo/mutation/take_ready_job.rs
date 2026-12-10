use crate::repo::DbExt;
use crate::{AppError, api};
use chrono::Utc;
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub async fn take_ready_job(
    db: &impl GenericClient,
    input: &api::input::JobTake,
) -> Result<Option<api::object::RunningJob>, AppError> {
    let now = Utc::now();
    let running_job_id = Uuid::now_v7();

    // Find a candidate, if possible. While the queue is disabled (queue_control) nothing is a
    // candidate, so the worker is told there's no job, exactly as if the queue were empty.
    let candidate = db
        .query_opt_cached(
            "SELECT job_id, jgraph_id, image, bin, split, max_memory_mb, max_runtime_m
               FROM ready_job
              WHERE max_memory_mb <= $1
                AND (SELECT enabled FROM queue_control)
              ORDER BY priority DESC, jgraph_id ASC, queued_at ASC
              LIMIT 1
              FOR UPDATE SKIP LOCKED",
            &[&input.max_memory_mb],
        )
        .await?
        .as_ref()
        .map(|row| {
            Ok::<_, AppError>(api::object::RunningJob {
                id: running_job_id,
                job_id: row.try_get("job_id")?,
                jgraph_id: row.try_get("jgraph_id")?,
                image: row.try_get("image")?,
                bin: row.try_get("bin")?,
                split: row.try_get("split")?,
                max_memory_mb: row.try_get("max_memory_mb")?,
                max_runtime_m: row.try_get("max_runtime_m")?,
                last_heartbeat_at: now,
                started_at: now,
                worker_id: input.worker_id,
            })
        })
        .transpose()?;

    tracing::trace!("Found candidate: {:?}", candidate);

    if let Some(job) = &candidate {
        // Remove from ready queue
        db.execute_cached("DELETE FROM ready_job WHERE job_id = $1", &[&job.job_id])
            .await?;

        // Insert into running queue
        db.execute_cached(
            "INSERT INTO running_job
                    (id, job_id, jgraph_id, worker_id, max_memory_mb, max_runtime_m, last_heartbeat_at, started_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[
                &running_job_id,
                &job.job_id,
                &job.jgraph_id,
                &job.worker_id,
                &job.max_memory_mb,
                &job.max_runtime_m,
                &now,
                &now,
            ],
        )
        .await?;

        // Update job state
        db.execute_cached(
            "UPDATE job SET state = $1 WHERE id = $2",
            &[&api::object::JobState::Running, &job.job_id],
        )
        .await?;
    }

    Ok(candidate)
}
