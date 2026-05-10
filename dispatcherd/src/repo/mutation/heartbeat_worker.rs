use crate::{AppError, api, repo::DbExt};
use chrono::Utc;
use deadpool_postgres::GenericClient;

pub async fn heartbeat_worker(
    db: &impl GenericClient,
    input: &api::input::WorkerHeartbeat,
) -> Result<api::output::WorkerHeartbeat, AppError> {
    let now = Utc::now();

    // Update worker table
    db.execute_cached(
        "INSERT INTO worker (
            id, ephemeral, hostname, os_version,
            cpu_total, memory_total_b, swap_total_b,
            cpu_used_pct, memory_used_b, swap_used_b,
            started_at, first_heartbeat_at, last_heartbeat_at
        ) VALUES (
            $1, $2, $3, $4,
            $5, $6, $7,
            $8, $9, $10,
            $11, $12, $12
        ) ON CONFLICT (id) DO UPDATE SET
            last_heartbeat_at = $12,
            cpu_used_pct = excluded.cpu_used_pct,
            memory_used_b = excluded.memory_used_b,
            swap_used_b = excluded.swap_used_b",
        &[
            &input.worker_id,
            &input.ephemeral,
            &input.hostname,
            &input.os_version,
            &input.cpu_total,
            &input.memory_total_b,
            &input.swap_total_b,
            &input.cpu_used_pct,
            &input.memory_used_b,
            &input.swap_used_b,
            &input.started_at,
            &now,
        ],
    )
    .await?;

    // Early out if there's nothing to heartbeat
    if input.running_job_ids.is_empty() {
        return Ok(api::output::WorkerHeartbeat {
            canceled_running_job_ids: Vec::new(),
        });
    }

    // Update the last heartbeat tracker for each running job
    let update_stmt = db
        .prepare_cached(
            "UPDATE running_job
                SET last_heartbeat_at = $1
              WHERE id = $2
                AND worker_id = $3",
        )
        .await?;

    // Track which jobs no longer exist (likely reaped, deleted, etc.)
    // TODO: Can we optimize this for fewer trips?
    let mut canceled_running_job_ids = Vec::new();
    for running_job_id in &input.running_job_ids {
        let updated = db
            .execute(&update_stmt, &[&now, &running_job_id, &input.worker_id])
            .await?;

        if updated == 0 {
            canceled_running_job_ids.push(*running_job_id);
        }
    }

    Ok(api::output::WorkerHeartbeat {
        canceled_running_job_ids,
    })
}
