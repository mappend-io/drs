use crate::AppError;
use crate::repo::DbExt;
use deadpool_postgres::GenericClient;

pub use context::*;
pub use jgraph::*;
pub use job::*;
pub use job_attempt::*;
pub use running_job::*;

pub mod context;
pub mod jgraph;
pub mod job;
pub mod job_attempt;
pub mod running_job;

pub async fn get_ready_job_count(db: &impl GenericClient) -> Result<u64, AppError> {
    let count: i64 = db
        .query_one_cached("SELECT COUNT(*) FROM ready_job", &[])
        .await?
        .get(0);
    Ok(count as u64)
}

pub async fn get_running_job_count(db: &impl GenericClient) -> Result<u64, AppError> {
    let count: i64 = db
        .query_one_cached("SELECT COUNT(*) FROM running_job", &[])
        .await?
        .get(0);
    Ok(count as u64)
}

pub async fn get_alive_worker_count(db: &impl GenericClient) -> Result<u64, AppError> {
    let count: i64 = db
        .query_one_cached(
            "SELECT COUNT(*) FROM worker WHERE last_heartbeat_at > NOW() - INTERVAL '5 minutes'",
            &[],
        )
        .await?
        .get(0);
    Ok(count as u64)
}

pub async fn get_alive_worker_cpu_count(db: &impl GenericClient) -> Result<u64, AppError> {
    let count: i64 = db
        .query_one_cached(
            "SELECT COALESCE(SUM(cpu_total), 0)::bigint FROM worker WHERE last_heartbeat_at > NOW() - INTERVAL '5 minutes'",
            &[],
        )
        .await?
        .get(0);
    Ok(count as u64)
}
