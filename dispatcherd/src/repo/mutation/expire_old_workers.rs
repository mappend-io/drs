use crate::AppError;
use chrono::Utc;
use deadpool_postgres::GenericClient;

pub async fn expire_old_workers(
    db: &impl GenericClient,
    max_age: chrono::Duration,
) -> Result<u64, AppError> {
    let now = Utc::now();
    let cutoff = now - max_age;
    let limit = 1000_i64;

    let stmt = db
        .prepare_cached(
            "DELETE FROM worker
              WHERE id IN (
                  SELECT id FROM worker
                   WHERE last_heartbeat_at < $1
                   ORDER BY last_heartbeat_at ASC
                   LIMIT $2
              )",
        )
        .await?;

    let deleted = db.execute(&stmt, &[&cutoff, &limit]).await?;

    Ok(deleted)
}
