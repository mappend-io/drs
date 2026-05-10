use crate::repo::{self, DbExt};
use crate::{AppError, api};
use askama::Template;
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use uuid::Uuid;

struct ReadyJobRow {
    job_id: Uuid,
    jgraph_id: Uuid,
    context_id: Option<Uuid>,
    priority: i64,
    queued_at: DateTime<Utc>,
    image: String,
    label: String,
    bin: String,
    split: bool,
    max_memory_mb: i32,
    max_runtime_m: i32,
    attempt: i32,
    jgraph_label: String,
    context_label: Option<String>,
}

#[derive(Template)]
#[template(path = "job/ready_jobs.html")]
pub struct ReadyJobsView {
    pub ready_jobs: Vec<ReadyJobRow>,
}

pub async fn ready_jobs(db: &impl GenericClient) -> Result<ReadyJobsView, AppError> {
    let ready_jobs = db.query_cached(
        "SELECT r.job_id, r.jgraph_id, r.priority, r.queued_at, r.image, r.bin, r.split, r.max_memory_mb, r.max_runtime_m,
                j.label as job_label,
                g.label as jgraph_label, g.context_id,
                c.label as context_label
            FROM ready_job r
            LEFT JOIN job j ON j.id = r.job_id
            LEFT JOIN jgraph g ON g.id = r.jgraph_id
            LEFT JOIN context c ON c.id = g.context_id
           ORDER BY priority DESC, queued_at DESC, r.job_id DESC
           LIMIT 1000",
            &[])
    .await?
    .into_iter()
    .map(|row| Ok::<_, AppError>(ReadyJobRow {
        job_id: row.try_get("job_id")?,
        jgraph_id: row.try_get("jgraph_id")?,
        max_memory_mb: row.try_get("max_memory_mb")?,
        max_runtime_m: row.try_get("max_runtime_m")?,
        image: row.try_get("image")?,
        bin: row.try_get("bin")?,
        split: row.try_get("split")?,
        label: row.try_get("job_label")?,
        attempt: 0, // TODO
        priority: row.try_get("priority")?,
        queued_at: row.try_get("queued_at")?,
        jgraph_label: row.try_get("jgraph_label")?,
        context_id: row.try_get("context_id")?,
        context_label: row.try_get("context_label")?,
    }))
    .collect::<Result<Vec<_>, _>>()?;

    Ok(ReadyJobsView { ready_jobs })
}

struct FailedJobRow {
    attempt_id: Uuid,
    job_id: Uuid,
    jgraph_id: Uuid,
    context_id: Option<Uuid>,
    failed_at: DateTime<Utc>,
    label: String,
    bin: String,
    split: bool,
    memory_peak_bytes: i64,
    runtime_ms: i64,
    failure_reason: Option<api::object::FailureReason>,
    stdout_zst_path: Option<String>,
    stderr_zst_path: Option<String>,
    stderr_tail: Option<String>,
    jgraph_label: String,
    context_label: Option<String>,
    worker_id: Option<Uuid>,
    worker_hostname: Option<String>,
}

impl FailedJobRow {
    fn reason_excerpt(&self) -> String {
        if let Some(r) = &self.failure_reason {
            use api::object::FailureReason;
            match r {
                FailureReason::Unknown(s) => s.clone(),
                FailureReason::Canceled => "Canceled".to_string(),
                FailureReason::MemoryExceeded => "Memory exceeded".to_string(),
                FailureReason::RuntimeExceeded => "Runtime exceeded".to_string(),
                FailureReason::NonEmptyStderr => "Non-empty stderr".to_string(),
                FailureReason::NonZeroExitCode(code) => format!("Non-zero exit: {}", code),
                FailureReason::Signal(signal) => format!("Signal: {}", signal),
            }
        } else {
            String::new()
        }
    }
}

#[derive(Template)]
#[template(path = "job/failed_jobs.html")]
pub struct FailedJobsView {
    pub failed_jobs: Vec<FailedJobRow>,
}

pub async fn failed_jobs(db: &impl GenericClient) -> Result<FailedJobsView, AppError> {
    let failed_jobs = db
        .query_cached(
            "SELECT a.id, a.job_id, a.jgraph_id, a.worker_id, a.completed_at,
                a.runtime_ms, a.memory_peak_bytes, a.failure_reason,
                a.stdout_zst_path, a.stderr_zst_path, a.stderr_tail,
                j.label as job_label, j.bin, j.split,
                g.label as jgraph_label, g.context_id,
                c.label as context_label,
                w.hostname as worker_hostname
              FROM job_attempt a
              LEFT JOIN job j ON j.id = a.job_id
              LEFT JOIN jgraph g ON g.id = a.jgraph_id
              LEFT JOIN context c ON c.id = g.context_id
              LEFT JOIN worker w ON w.id = a.worker_id
             WHERE success = FALSE
             ORDER BY completed_at DESC
             LIMIT 1000",
            &[],
        )
        .await?
        .into_iter()
        .map(|row| {
            Ok::<_, AppError>(FailedJobRow {
                attempt_id: row.try_get("id")?,
                job_id: row.try_get("job_id")?,
                jgraph_id: row.try_get("jgraph_id")?,
                bin: row.try_get("bin")?,
                split: row.try_get("split")?,
                label: row.try_get("job_label")?,
                jgraph_label: row.try_get("jgraph_label")?,
                context_id: row.try_get("context_id")?,
                context_label: row.try_get("context_label")?,
                failed_at: row.try_get("completed_at")?,
                failure_reason: row
                    .try_get::<_, Option<serde_json::Value>>("failure_reason")?
                    .and_then(|v| serde_json::from_value(v).ok()),
                memory_peak_bytes: row.try_get("memory_peak_bytes")?,
                runtime_ms: row.try_get("runtime_ms")?,
                stdout_zst_path: row.try_get("stdout_zst_path")?,
                stderr_zst_path: row.try_get("stderr_zst_path")?,
                stderr_tail: row.try_get("stderr_tail")?,
                worker_id: row.try_get("worker_id")?,
                worker_hostname: row.try_get("worker_hostname")?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(FailedJobsView { failed_jobs })
}

pub struct JobAttemptDetailView {
    attempt_id: Uuid,
    memory_peak_bytes: i64,
    runtime_ms: i64,
    success: bool,
    failure_reason: Option<api::object::FailureReason>,
    stdout_zst_path: Option<String>,
    stderr_zst_path: Option<String>,
    stderr_tail: Option<String>,
    worker_id: Option<Uuid>,
    worker_hostname: Option<String>,
    started_at: DateTime<Utc>,
    completed_at: DateTime<Utc>,
}

#[derive(Template)]
#[template(path = "job/detail.html")]
pub struct JobDetailView {
    job: api::object::Job,
    jgraph_label: String,
    context_id: Option<Uuid>,
    context_label: Option<String>,
    attempts: Vec<JobAttemptDetailView>,
}

pub async fn detail(db: &impl GenericClient, job_id: Uuid) -> Result<JobDetailView, AppError> {
    let job_row = db
        .query_opt_cached(
            "SELECT j.id, j.jgraph_id, j.parent_job_id, j.state, j.uid, j.label, j.split, j.bin, j.image,
                j.max_memory_mb, j.max_runtime_m, j.next_max_memory_mb, j.next_max_runtime_m, j.max_reaps, j.max_retries,
                j.reaps_remaining, j.retries_remaining, j.last_runtime_ms, j.created_at, j.completed_at,
                g.label as jgraph_label, c.id as context_id, c.label as context_label
              FROM job j
              LEFT JOIN jgraph g on g.id = j.jgraph_id
              LEFT JOIN context c on c.id = g.context_id
             WHERE j.id = $1",
            &[&job_id],
        )
        .await?
        .ok_or(AppError::NotFound)?;

    let job = crate::repo::query::row_to_job(&job_row)?;

    let attempts = db
        .query_cached(
            "SELECT a.id, a.worker_id, a.started_at, a.completed_at, a.success,
                a.runtime_ms, a.memory_peak_bytes, a.failure_reason,
                a.stdout_zst_path, a.stderr_zst_path, a.stderr_tail,
                w.hostname as worker_hostname
              FROM job_attempt a
              LEFT JOIN worker w ON w.id = a.worker_id
             WHERE a.job_id = $1
             ORDER BY completed_at ASC",
            &[&job_id],
        )
        .await?
        .into_iter()
        .map(|row| {
            Ok::<_, AppError>(JobAttemptDetailView {
                attempt_id: row.try_get("id")?,
                success: row.try_get("success")?,
                failure_reason: row
                    .try_get::<_, Option<serde_json::Value>>("failure_reason")?
                    .and_then(|v| serde_json::from_value(v).ok()),
                memory_peak_bytes: row.try_get("memory_peak_bytes")?,
                runtime_ms: row.try_get("runtime_ms")?,
                stdout_zst_path: row.try_get("stdout_zst_path")?,
                stderr_zst_path: row.try_get("stderr_zst_path")?,
                stderr_tail: row.try_get("stderr_tail")?,
                worker_id: row.try_get("worker_id")?,
                worker_hostname: row.try_get("worker_hostname")?,
                started_at: row.try_get("started_at")?,
                completed_at: row.try_get("completed_at")?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(JobDetailView {
        job,
        jgraph_label: job_row.try_get("jgraph_label")?,
        context_id: job_row.try_get("context_id")?,
        context_label: job_row.try_get("context_label")?,
        attempts,
    })
}
