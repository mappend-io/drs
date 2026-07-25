use crate::api::object::{JgraphState, JobState};
use crate::repo::DbExt;
use crate::{AppError, api};
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub async fn expire_orphan_jobs(
    db: &impl GenericClient,
    max_age: chrono::Duration,
) -> Result<u64, AppError> {
    let now = Utc::now();
    let cutoff = now - max_age;
    let limit = 1000_i64;

    struct Orphan {
        id: Uuid,
        job_id: Uuid,
        jgraph_id: Uuid,
        worker_id: Uuid,
        started_at: DateTime<Utc>,
        max_memory_mb: i32,
        max_runtime_m: i32,
    }

    let mut jgraphs_to_settle = std::collections::HashSet::new();

    // Delete (and return info from) all running jobs that haven't heartbeated since `cutoff`.
    let orphans: Vec<Orphan> = db
        .query_cached(
            "DELETE FROM running_job
              WHERE id IN (
                SELECT id FROM running_job
                 WHERE last_heartbeat_at < $1
                 ORDER BY last_heartbeat_at ASC
                 LIMIT $2
              )
             RETURNING id, job_id, jgraph_id, max_memory_mb, max_runtime_m, worker_id, started_at",
            &[&cutoff, &limit],
        )
        .await?
        .into_iter()
        .map(|row| {
            Ok(Orphan {
                id: row.try_get("id")?,
                job_id: row.try_get("job_id")?,
                jgraph_id: row.try_get("jgraph_id")?,
                max_memory_mb: row.try_get("max_memory_mb")?,
                max_runtime_m: row.try_get("max_runtime_m")?,
                worker_id: row.try_get("worker_id")?,
                started_at: row.try_get("started_at")?,
            })
        })
        .collect::<Result<_, AppError>>()?;

    for orphan in &orphans {
        struct OrphanLookup {
            reaps_remaining: i32,
            jgraph_state: JgraphState,
            jgraph_priority: i64,
        }

        // Get the orphan job's reaps remaining and jgraph state
        let lookup = db
            .query_opt_cached(
                "SELECT j.reaps_remaining, g.state, g.priority
                   FROM job j
                   JOIN jgraph g ON g.id = j.jgraph_id
                  WHERE j.id = $1
                    FOR UPDATE OF g",
                &[&orphan.job_id],
            )
            .await?
            .map(|row| -> Result<_, AppError> {
                Ok(OrphanLookup {
                    reaps_remaining: row.try_get(0)?,
                    jgraph_state: row.try_get(1)?,
                    jgraph_priority: row.try_get(2)?,
                })
            })
            .transpose()?
            .ok_or(AppError::Other("Could not find job for orphan".into()))?;

        // We'll encode this into jsonb on insert
        let reason_json: serde_json::Value =
            serde_json::to_value(&api::object::FailureReason::Canceled)?;

        // Record the failed attempt
        db.execute_cached(
                "INSERT INTO job_attempt
                        (id, job_id, jgraph_id, worker_id, max_memory_mb, max_runtime_m, started_at, completed_at, success, failure_reason)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                        &[
                            &orphan.id,
                            &orphan.job_id,
                            &orphan.jgraph_id,
                            &orphan.worker_id,
                            &orphan.max_memory_mb,
                            &orphan.max_runtime_m,
                            &orphan.started_at,
                            &now,
                            &false,
                            &reason_json,
                        ]
            ).await?;

        // Consume a reap and set the job back to ready
        if lookup.reaps_remaining > 0 {
            // Update job state to ready, decrement reaps remaining
            db.execute_cached(
                "UPDATE job
                    SET state = $1,
                        reaps_remaining = reaps_remaining - 1
                  WHERE id = $2",
                &[&JobState::Ready, &orphan.job_id],
            )
            .await?;

            // Only re-queue it if the jgraph is still running
            if matches!(lookup.jgraph_state, JgraphState::Running) {
                db.execute_cached(
                    "INSERT INTO ready_job
                            (job_id, jgraph_id, priority, queued_at, image, bin, split, max_memory_mb, max_runtime_m)
                     SELECT  id, $1, $2, $3, image, bin, split, next_max_memory_mb, next_max_runtime_m
                       FROM job
                      WHERE id = $4",
                &[
                    &orphan.jgraph_id,
                    &lookup.jgraph_priority,
                    &now,
                    &orphan.job_id,
                ]).await?;
            } else {
                jgraphs_to_settle.insert(orphan.jgraph_id);
            }

            // The job's been re-enqueued, no further action
            continue;
        }

        // No reaps remain, fail the job
        // NOTE: Not setting last_runtime_ms on the job, it was reaped and wouldn't be meaningful
        db.execute_cached(
            "UPDATE job
                SET state = $1, completed_at = $2
              WHERE id = $3",
            &[&JobState::Failed, &now, &orphan.job_id],
        )
        .await?;

        // Set the jgraph to failing
        db.execute_cached(
            "UPDATE jgraph SET state = $1 WHERE id = $2",
            &[&JgraphState::Failing, &orphan.jgraph_id],
        )
        .await?;

        // Remove all ready jobs
        // TODO: Consider after jobs, align this with other failure transitions
        db.execute_cached(
            "DELETE FROM ready_job WHERE jgraph_id = $1",
            &[&orphan.jgraph_id],
        )
        .await?;

        // FUTURE: This might unblock an "after" job for cleanup, but not addressing that yet

        jgraphs_to_settle.insert(orphan.jgraph_id);
    }

    for jgraph_id in jgraphs_to_settle {
        super::settle_jgraph_state(db, jgraph_id, &now).await?;
    }

    metrics::counter!("orphan_jobs_reaped_total").increment(orphans.len() as u64);

    Ok(orphans.len() as u64)
}
