use crate::repo::DbExt;
use crate::{AppError, api};
use deadpool_postgres::GenericClient;
use tokio_postgres::Row;
use uuid::Uuid;

pub fn row_to_job_attempt(row: &Row) -> Result<api::object::JobAttempt, AppError> {
    Ok(api::object::JobAttempt {
        id: row.try_get("id")?,
        job_id: row.try_get("job_id")?,
        jgraph_id: row.try_get("jgraph_id")?,
        worker_id: row.try_get("worker_id")?,
        started_at: row.try_get("started_at")?,
        completed_at: row.try_get("completed_at")?,
        success: row.try_get("success")?,
        runtime_ms: row.try_get("runtime_ms")?,
        memory_peak_bytes: row.try_get("memory_peak_bytes")?,
        failure_reason: row
            .try_get::<_, Option<serde_json::Value>>("failure_reason")?
            .and_then(|v| serde_json::from_value(v).ok()),
        stdout_zst_path: row.try_get("stdout_zst_path")?,
        stderr_zst_path: row.try_get("stderr_zst_path")?,
        stderr_tail: row.try_get("stderr_tail")?,
    })
}

pub async fn get_job_attempt(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<Option<api::object::JobAttempt>, AppError> {
    db.query_opt_cached(
        "SELECT id, job_id, jgraph_id, worker_id, started_at, completed_at,
                success, runtime_ms, memory_peak_bytes, failure_reason,
                stdout_zst_path, stderr_zst_path, stderr_tail
           FROM job_attempt
          WHERE id = $1",
        &[&id],
    )
    .await?
    .as_ref()
    .map(row_to_job_attempt)
    .transpose()
}
