use crate::AppError;
use crate::api;
use crate::api::object::{JgraphState, JobState};
use crate::repo::DbExt;
use chrono::Utc;
use deadpool_postgres::GenericClient;
use uuid::Uuid;

// TODO: Note that a running -> failed job can unblock a successor if it was After kind
pub async fn return_failed_job(
    db: &impl GenericClient,
    running_job_id: Uuid,
    input: &api::input::JobReturn,
    stdout_zst_path: &Option<String>,
    stderr_zst_path: &Option<String>,
    stderr_tail: &str,
) -> Result<(), AppError> {
    let now = Utc::now();

    let failure_reason = match &input.outcome {
        api::input::JobReturnOutcome::Failure(reason) => reason,
        api::input::JobReturnOutcome::Success => {
            return Err(AppError::Other(
                "return_failed_job called with Succeeded outcome".into(),
            ));
        }
    };

    // Find the running job, return NotFound if we can't
    struct RunningJobLookup {
        job_id: Uuid,
        jgraph_id: Uuid,
        worker_id: Uuid,
        retries_remaining: i32,
        reaps_remaining: i32,
        next_max_memory_mb: i32,
        next_max_runtime_m: i32,
        jgraph_state: JgraphState,
        jgraph_priority: i64,
    }

    let rjob = db.query_opt_cached(
        "SELECT r.job_id, r.jgraph_id, r.worker_id, j.retries_remaining, j.next_max_memory_mb, j.next_max_runtime_m, g.state, g.priority, j.reaps_remaining
           FROM running_job r
           JOIN job j ON j.id = r.job_id
           JOIN jgraph g ON g.id = r.jgraph_id
          WHERE r.id = $1
            FOR UPDATE OF g",
          &[&running_job_id]).await?
    .map(|row| -> Result<_, AppError> {
                Ok(RunningJobLookup {
                    job_id: row.try_get::<_, Uuid>(0)?,
                    jgraph_id: row.try_get::<_, Uuid>(1)?,
                    worker_id: row.try_get::<_, Uuid>(2)?,
                    retries_remaining: row.try_get::<_, i32>(3)?,
                    next_max_memory_mb: row.try_get::<_, i32>(4)?,
                    next_max_runtime_m: row.try_get::<_, i32>(5)?,
                    jgraph_state: row.try_get::<_, JgraphState>(6)?,
                    jgraph_priority: row.try_get::<_, i64>(7)?,
                    reaps_remaining: row.try_get::<_, i32>(8)?,
                })
            }).transpose()?
        .ok_or(AppError::NotFound)?;

    // Remove it from running_job
    db.execute_cached("DELETE FROM running_job WHERE id = $1", &[&running_job_id])
        .await?;

    // We'll encode this into jsonb on insert
    let reason_json: serde_json::Value = serde_json::to_value(failure_reason)?;

    // Record the failed attempt
    db.execute_cached(
        "INSERT INTO job_attempt
                (id, job_id, jgraph_id, worker_id, max_memory_mb, max_runtime_m,
                 started_at, completed_at, success, runtime_ms, memory_peak_bytes,
                 failure_reason, stdout_zst_path, stderr_zst_path, stderr_tail)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        &[
            &running_job_id,
            &rjob.job_id,
            &rjob.jgraph_id,
            &rjob.worker_id,
            &rjob.next_max_memory_mb,
            &rjob.next_max_runtime_m,
            &input.started_at,
            &input.completed_at,
            &false,
            &input.actual_runtime_ms,
            &input.actual_memory_b,
            &reason_json,
            &stdout_zst_path,
            &stderr_zst_path,
            &stderr_tail,
        ],
    )
    .await?;

    // A worker fault means the job's code never ran, so it uses a reap (the budget for jobs lost
    // through no fault of their own, as when an orphaned job is reaped) instead of a retry
    let worker_fault = matches!(failure_reason, api::object::FailureReason::WorkerFault(_));
    let attempts_remaining = if worker_fault {
        rjob.reaps_remaining
    } else {
        rjob.retries_remaining
    };

    if attempts_remaining > 0 {
        if worker_fault {
            // Nothing ran, so the job's limits and last runtime stay as they were
            db.execute_cached(
                "UPDATE job
                    SET state = $1,
                        reaps_remaining = reaps_remaining - 1
                  WHERE id = $2",
                &[&JobState::Ready, &rjob.job_id],
            )
            .await?;
        } else {
            // Bump memory/runtime ceiling if that's what failed it
            let (new_next_max_memory_mb, new_next_max_runtime_m) = match failure_reason {
                api::object::FailureReason::MemoryExceeded => {
                    (rjob.next_max_memory_mb * 2, rjob.next_max_runtime_m)
                }
                api::object::FailureReason::RuntimeExceeded => {
                    (rjob.next_max_memory_mb, rjob.next_max_runtime_m * 2)
                }
                _ => (rjob.next_max_memory_mb, rjob.next_max_runtime_m),
            };

            // Decrement retries, bump memory/runtime and put the job back to Ready
            db.execute_cached(
                "UPDATE job
                    SET state = $1,
                        retries_remaining = retries_remaining - 1,
                        last_runtime_ms = $2,
                        next_max_memory_mb = $3,
                        next_max_runtime_m = $4
                  WHERE id = $5",
                &[
                    &JobState::Ready,
                    &input.actual_runtime_ms,
                    &new_next_max_memory_mb,
                    &new_next_max_runtime_m,
                    &rjob.job_id,
                ],
            )
            .await?;
        }

        // Re-add to ready_job only if the graph is still Running
        if matches!(rjob.jgraph_state, JgraphState::Running) {
            db.execute_cached(
                    "INSERT INTO ready_job
                            (job_id, jgraph_id,  priority,  queued_at, image, bin, split, max_memory_mb,      max_runtime_m)
                     SELECT  id, $1, $2, $3, image, bin, split, next_max_memory_mb, next_max_runtime_m
                       FROM job
                      WHERE id = $4
                        AND NOT EXISTS (SELECT 1 FROM ready_job WHERE job_id = $4)",
                &[
                    &rjob.jgraph_id,
                    &rjob.jgraph_priority,
                    &now,
                    &rjob.job_id,
                ]).await?;
        }

        if worker_fault {
            metrics::counter!("jobs_requeued_after_worker_fault_total").increment(1);
        } else {
            metrics::counter!("jobs_retried_total").increment(1);
        }

        super::settle_jgraph_state(db, rjob.jgraph_id, &now).await?;

        // If we retried it, we're done: the jgraph won't transition
        return Ok(());
    }

    // No more retries (or reaps, for a worker fault), fail the job
    db.execute_cached(
        "UPDATE job
            SET state = $1,
                completed_at = $2,
                last_runtime_ms = $3
          WHERE id = $4",
        &[
            &JobState::Failed,
            &input.completed_at,
            &input.actual_runtime_ms,
            &rjob.job_id,
        ],
    )
    .await?;

    // TODO: Unblock after successors

    // Start by transitioning the jgraph to failing
    db.execute_cached(
        "UPDATE jgraph SET state = $1 WHERE id = $2",
        &[&JgraphState::Failing, &rjob.jgraph_id],
    )
    .await?;

    // Choice: I'm letting any running jobs continue to run their course. We
    // could just clear our running_job for this graph, set those to canceled,
    // and move on.

    // And drain the ready jobs
    // TODO: "after" deps aren't dealt with properly here
    db.execute_cached(
        "DELETE FROM ready_job WHERE jgraph_id = $1",
        &[&rjob.jgraph_id],
    )
    .await?;

    super::settle_jgraph_state(db, rjob.jgraph_id, &now).await?;

    metrics::counter!("jobs_failed_total",
        "reason" => failure_reason_as_metric_label(failure_reason)
    )
    .increment(1);

    Ok(())
}

pub fn failure_reason_as_metric_label(reason: &api::object::FailureReason) -> &'static str {
    use api::object::FailureReason;
    match reason {
        FailureReason::Unknown(_) => "unknown",
        FailureReason::NonZeroExitCode(_) => "non_zero_exit",
        FailureReason::MemoryExceeded => "memory_exceeded",
        FailureReason::RuntimeExceeded => "runtime_exceeded",
        FailureReason::Signal(_) => "signal",
        FailureReason::NonEmptyStderr => "non_empty_stderr",
        FailureReason::Canceled => "canceled",
        FailureReason::WorkerFault(_) => "worker_fault",
    }
}
