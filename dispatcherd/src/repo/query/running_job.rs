use crate::{AppError, api};
use deadpool_postgres::GenericClient;
use tokio_postgres::Row;
use uuid::Uuid;

pub fn row_to_running_job(row: &Row) -> Result<api::object::RunningJob, AppError> {
    Ok(api::object::RunningJob {
        id: row.try_get("id")?,
        job_id: row.try_get("job_id")?,
        jgraph_id: row.try_get("jgraph_id")?,
        worker_id: row.try_get("worker_id")?,
        started_at: row.try_get("started_at")?,
        last_heartbeat_at: row.try_get("last_heartbeat_at")?,
        max_memory_mb: row.try_get("max_memory_mb")?,
        max_runtime_m: row.try_get("max_runtime_m")?,
        image: row.try_get("image")?,
        bin: row.try_get("bin")?,
        split: row.try_get("split")?,
    })
}

pub async fn get_running_job(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<Option<api::object::RunningJob>, AppError> {
    let stmt = db
        .prepare_cached(
            "SELECT r.id, r.job_id, r.jgraph_id, r.worker_id, r.started_at, r.last_heartbeat_at,
                    r.max_memory_mb, r.max_runtime_m, j.image, j.bin, j.split
                FROM running_job r
                JOIN job j ON j.id = r.job_id
                WHERE r.id = $1",
        )
        .await?;
    db.query_opt(&stmt, &[&id])
        .await?
        .as_ref()
        .map(row_to_running_job)
        .transpose()
}

pub async fn get_running_job_by_job_id(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<Option<api::object::RunningJob>, AppError> {
    let stmt = db
        .prepare_cached(
            "SELECT r.id, r.job_id, r.jgraph_id, r.worker_id, r.started_at, r.last_heartbeat_at,
                    r.max_memory_mb, r.max_runtime_m, j.image, j.bin, j.split
                FROM running_job r
                JOIN job j ON j.id = r.job_id
                WHERE r.job_id = $1",
        )
        .await?;
    db.query_opt(&stmt, &[&id])
        .await?
        .as_ref()
        .map(row_to_running_job)
        .transpose()
}
