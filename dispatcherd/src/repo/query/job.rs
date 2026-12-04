use crate::repo::DbExt;
use crate::{AppError, api};
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use tokio_postgres::Row;
use uuid::Uuid;

pub fn row_to_job(row: &Row) -> Result<api::object::Job, AppError> {
    Ok(api::object::Job {
        id: row.try_get("id")?,
        jgraph_id: row.try_get("jgraph_id")?,
        parent_job_id: row.try_get("parent_job_id")?,
        state: row.try_get("state")?,
        uid: row.try_get("uid")?,
        label: row.try_get("label")?,
        split: row.try_get("split")?,
        bin: row.try_get("bin")?,
        image: row.try_get("image")?,
        max_memory_mb: row.try_get("max_memory_mb")?,
        max_runtime_m: row.try_get("max_runtime_m")?,
        next_max_memory_mb: row.try_get("next_max_memory_mb")?,
        next_max_runtime_m: row.try_get("next_max_runtime_m")?,
        max_reaps: row.try_get("max_reaps")?,
        max_retries: row.try_get("max_retries")?,
        reaps_remaining: row.try_get("reaps_remaining")?,
        retries_remaining: row.try_get("retries_remaining")?,
        last_runtime_ms: row.try_get("last_runtime_ms")?,
        created_at: row.try_get("created_at")?,
        completed_at: row.try_get("completed_at")?,
    })
}

pub async fn get_job(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<Option<api::object::Job>, AppError> {
    db.query_opt_cached(
        "SELECT id, jgraph_id, parent_job_id, state, uid, label, split, bin, image,
                max_memory_mb, max_runtime_m, next_max_memory_mb, next_max_runtime_m, max_reaps, max_retries,
                reaps_remaining, retries_remaining, last_runtime_ms, created_at, completed_at
           FROM job
          WHERE id = $1",
        &[&id],
    )
    .await?
    .as_ref()
    .map(row_to_job)
    .transpose()
}

pub async fn get_jobs_for_jgraph(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<Vec<api::object::Job>, AppError> {
    db.query_cached(
        "SELECT id, jgraph_id, parent_job_id, state, uid, label, split, bin, image,
                max_memory_mb, max_runtime_m, next_max_memory_mb, next_max_runtime_m, max_reaps, max_retries,
                reaps_remaining, retries_remaining, last_runtime_ms, created_at, completed_at
           FROM job
          WHERE jgraph_id = $1
          ORDER BY id ASC",
        &[&id],
    )
    .await?
    .iter()
    .map(row_to_job)
    .collect::<Result<Vec<_>, _>>()
}

/// Job states for a jgraph, in the same order as `get_jobs_for_jgraph` (the DAG view's live
/// updates rely on the two lining up).
pub async fn get_job_states_for_jgraph(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<Vec<api::object::JobState>, AppError> {
    db.query_cached(
        "SELECT state FROM job WHERE jgraph_id = $1 ORDER BY id ASC",
        &[&id],
    )
    .await?
    .iter()
    .map(|row| Ok(row.try_get("state")?))
    .collect()
}

/// Window over which the DAG view measures recent throughput for its ETA.
pub const JGRAPH_THROUGHPUT_WINDOW_S: f64 = 300.0;

/// Inputs for a jgraph's progress estimate, all on the database's clock.
pub struct JgraphTiming {
    /// Jobs that finished within the last `JGRAPH_THROUGHPUT_WINDOW_S` seconds.
    pub recent_done: i64,
    /// When the jgraph's first job attempt started, if any has.
    pub first_started_at: Option<DateTime<Utc>>,
    pub now: DateTime<Utc>,
}

pub async fn get_jgraph_timing(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<JgraphTiming, AppError> {
    let row = db
        .query_one_cached(
            "SELECT (SELECT count(*) FROM job
                      WHERE jgraph_id = $1 AND completed_at > now() - make_interval(secs => $2)) AS recent_done,
                    (SELECT min(started_at) FROM job_attempt WHERE jgraph_id = $1) AS first_started_at,
                    now() AS now",
            &[&id, &JGRAPH_THROUGHPUT_WINDOW_S],
        )
        .await?;
    Ok(JgraphTiming {
        recent_done: row.try_get("recent_done")?,
        first_started_at: row.try_get("first_started_at")?,
        now: row.try_get("now")?,
    })
}

pub async fn get_job_dependencies_for_jgraph(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<Vec<api::object::JobDependency>, AppError> {
    db.query_cached(
        "SELECT d.job_id, d.depends_on_job_id, d.kind
           FROM job_dependency d
           LEFT JOIN job j ON j.id = d.job_id
          WHERE j.jgraph_id = $1
          ORDER BY d.job_id ASC",
        &[&id],
    )
    .await?
    .iter()
    .map(|row| {
        Ok(api::object::JobDependency {
            job_id: row.try_get("job_id")?,
            depends_on_job_id: row.try_get("depends_on_job_id")?,
            kind: row.try_get("kind")?,
        })
    })
    .collect::<Result<Vec<_>, _>>()
}
