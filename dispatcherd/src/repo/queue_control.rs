//! The system-wide switch for handing out jobs (see `take_ready_job`).

use crate::AppError;
use crate::repo::DbExt;
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;

#[derive(Clone, Debug)]
pub struct QueueControl {
    /// Whether take requests are handed jobs.
    pub enabled: bool,
    /// When `enabled` last changed.
    pub updated_at: DateTime<Utc>,
}

/// Read the switch.
///
/// # Errors
///
/// Returns an error if the database query fails.
pub async fn get_queue_control(db: &impl GenericClient) -> Result<QueueControl, AppError> {
    let row = db
        .query_one_cached("SELECT enabled, updated_at FROM queue_control", &[])
        .await?;
    Ok(QueueControl {
        enabled: row.try_get("enabled")?,
        updated_at: row.try_get("updated_at")?,
    })
}

/// Enable or disable handing out jobs. Setting it to its current value changes nothing, so
/// `updated_at` keeps meaning "when it last changed".
///
/// # Errors
///
/// Returns an error if a database query fails.
pub async fn set_queue_enabled(
    db: &impl GenericClient,
    enabled: bool,
) -> Result<QueueControl, AppError> {
    db.execute_cached(
        "UPDATE queue_control SET enabled = $1, updated_at = now() WHERE enabled <> $1",
        &[&enabled],
    )
    .await?;
    get_queue_control(db).await
}
