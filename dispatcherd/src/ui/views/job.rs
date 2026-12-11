use super::filters;
use crate::repo::DbExt;
use crate::{AppError, api};
use askama::Template;
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use serde::Deserialize;
use uuid::Uuid;

fn default_limit() -> i64 {
    100
}

#[derive(Deserialize)]
pub struct ListParams {
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_limit")]
    pub limit: i64,
}

pub struct ReadyJobRow {
    pub job_id: Uuid,
    pub _jgraph_id: Uuid,
    pub priority: i64,
    pub queued_at: DateTime<Utc>,
    pub _image: String,
    pub label: String,
    pub _bin: String,
    pub _split: bool,
    pub max_memory_mb: i32,
    pub max_runtime_m: i32,
    pub jgraph_label: String,
    pub context: String,
}

#[derive(Template)]
#[template(path = "job/ready_jobs.html")]
pub struct ReadyJobsView {
    pub top_nav: &'static str,
    pub ready_jobs: Vec<ReadyJobRow>,
}

pub async fn ready_jobs(
    db: &impl GenericClient,
    params: &ListParams,
) -> Result<ReadyJobsView, AppError> {
    let filter = if params.label.is_empty() {
        "%".to_string()
    } else {
        format!("%{}%", params.label)
    };

    let ready_jobs = db.query_cached(
        "SELECT r.job_id, r.jgraph_id, r.priority, r.queued_at, r.image, r.bin, r.split, r.max_memory_mb, r.max_runtime_m,
                j.label as job_label,
                g.label as jgraph_label, g.context
            FROM ready_job r
            LEFT JOIN job j ON j.id = r.job_id
            LEFT JOIN jgraph g ON g.id = r.jgraph_id
           WHERE ($1::text IS NULL OR j.label ILIKE $1)
           ORDER BY priority DESC, queued_at DESC, r.job_id DESC
           LIMIT $2",
            &[&filter, &params.limit])
    .await?
    .into_iter()
    .map(|row| {
        Ok::<_, AppError>(ReadyJobRow {
            job_id: row.try_get("job_id")?,
            _jgraph_id: row.try_get("jgraph_id")?,
            max_memory_mb: row.try_get("max_memory_mb")?,
            max_runtime_m: row.try_get("max_runtime_m")?,
            _image: row.try_get("image")?,
            _bin: row.try_get("bin")?,
            _split: row.try_get("split")?,
            label: row.try_get("job_label")?,
            priority: row.try_get("priority")?,
            queued_at: row.try_get("queued_at")?,
            jgraph_label: row.try_get("jgraph_label")?,
            context: row.try_get("context")?,
        })
    })
    .collect::<Result<Vec<_>, _>>()?;

    Ok(ReadyJobsView {
        top_nav: "jobs",
        ready_jobs,
    })
}

pub struct RunningJobRow {
    pub job_id: Uuid,
    pub label: String,
    pub worker_hostname: Option<String>,
    pub max_memory_mb: i32,
    pub max_runtime_m: i32,
    pub jgraph_label: String,
    pub context: String,
    pub started_at: DateTime<Utc>,
}

#[derive(Template)]
#[template(path = "job/running_jobs.html")]
pub struct RunningJobsView {
    pub top_nav: &'static str,
    pub running_jobs: Vec<RunningJobRow>,
}

pub async fn running_jobs(db: &impl GenericClient) -> Result<RunningJobsView, AppError> {
    let running_jobs = db
        .query_cached(
            "SELECT r.job_id, r.jgraph_id,
                r.max_memory_mb, r.max_runtime_m,
                r.started_at,
                j.label as job_label,
                g.label as jgraph_label, g.context,
                w.hostname as worker_hostname
            FROM running_job r
            LEFT JOIN job j ON j.id = r.job_id
            LEFT JOIN jgraph g ON g.id = r.jgraph_id
            LEFT JOIN worker w ON w.id = r.worker_id
           ORDER BY r.started_at ASC, r.job_id ASC
           LIMIT 100",
            &[],
        )
        .await?
        .into_iter()
        .map(|row| {
            Ok::<_, AppError>(RunningJobRow {
                job_id: row.try_get("job_id")?,
                max_memory_mb: row.try_get("max_memory_mb")?,
                max_runtime_m: row.try_get("max_runtime_m")?,
                label: row.try_get("job_label")?,
                jgraph_label: row.try_get("jgraph_label")?,
                context: row.try_get("context")?,
                worker_hostname: row.try_get("worker_hostname")?,
                started_at: row.try_get("started_at")?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(RunningJobsView {
        top_nav: "jobs",
        running_jobs,
    })
}

pub struct FailedJobRow {
    pub attempt_id: Uuid,
    pub job_id: Uuid,
    pub _jgraph_id: Uuid,
    pub failed_at: DateTime<Utc>,
    pub label: String,
    pub _bin: String,
    pub _split: bool,
    pub max_memory_mb: i32,
    pub max_runtime_m: i32,
    pub memory_peak_bytes: Option<i64>,
    pub runtime_ms: Option<i64>,
    pub failure_reason: Option<api::object::FailureReason>,
    pub _stdout_zst_path: Option<String>,
    pub _stderr_zst_path: Option<String>,
    pub _stderr_tail: Option<String>,
    pub jgraph_label: String,
    pub context: String,
    pub _worker_id: Option<Uuid>,
    pub worker_hostname: Option<String>,
}

impl FailedJobRow {
    fn reason_full(&self) -> String {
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
                FailureReason::WorkerFault(s) => format!("Worker fault: {s}"),
            }
        } else {
            String::new()
        }
    }

    fn reason_excerpt(&self) -> String {
        const REASON_EXCERPT_MAX_LEN: usize = 30;
        let full = self.reason_full();
        if full.chars().count() <= REASON_EXCERPT_MAX_LEN {
            full
        } else {
            let truncated: String = full.chars().take(REASON_EXCERPT_MAX_LEN).collect();
            format!("{truncated}...")
        }
    }
}

#[derive(Template)]
#[template(path = "job/retried_jobs.html")]
pub struct RetriedJobsView {
    pub top_nav: &'static str,
    pub failed_jobs: Vec<FailedJobRow>,
}

pub async fn retried_jobs(db: &impl GenericClient) -> Result<RetriedJobsView, AppError> {
    let failed_jobs = db
        .query_cached(
            "SELECT a.id, a.job_id, a.jgraph_id, a.worker_id, a.completed_at,
                a.max_runtime_m, a.max_memory_mb,
                a.runtime_ms, a.memory_peak_bytes, a.failure_reason,
                a.stdout_zst_path, a.stderr_zst_path, a.stderr_tail,
                j.label as job_label, j.bin, j.split,
                g.label as jgraph_label, g.context,
                w.hostname as worker_hostname
              FROM job_attempt a
              LEFT JOIN job j ON j.id = a.job_id
              LEFT JOIN jgraph g ON g.id = a.jgraph_id
              LEFT JOIN worker w ON w.id = a.worker_id
             WHERE success = FALSE
             ORDER BY completed_at DESC
             LIMIT 100",
            &[],
        )
        .await?
        .into_iter()
        .map(|row| {
            Ok::<_, AppError>(FailedJobRow {
                attempt_id: row.try_get("id")?,
                job_id: row.try_get("job_id")?,
                _jgraph_id: row.try_get("jgraph_id")?,
                _bin: row.try_get("bin")?,
                _split: row.try_get("split")?,
                label: row.try_get("job_label")?,
                jgraph_label: row.try_get("jgraph_label")?,
                context: row.try_get("context")?,
                failed_at: row.try_get("completed_at")?,
                failure_reason: row
                    .try_get::<_, Option<serde_json::Value>>("failure_reason")?
                    .and_then(|v| serde_json::from_value(v).ok()),
                max_memory_mb: row.try_get("max_memory_mb")?,
                max_runtime_m: row.try_get("max_runtime_m")?,
                memory_peak_bytes: row.try_get("memory_peak_bytes")?,
                runtime_ms: row.try_get("runtime_ms")?,
                _stdout_zst_path: row.try_get("stdout_zst_path")?,
                _stderr_zst_path: row.try_get("stderr_zst_path")?,
                _stderr_tail: row.try_get("stderr_tail")?,
                _worker_id: row.try_get("worker_id")?,
                worker_hostname: row.try_get("worker_hostname")?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(RetriedJobsView {
        top_nav: "jobs",
        failed_jobs,
    })
}

#[derive(Template)]
#[template(path = "job/failed_jobs.html")]
pub struct FailedJobsView {
    pub top_nav: &'static str,
    pub failed_jobs: Vec<FailedJobRow>,
}

pub async fn failed_jobs(db: &impl GenericClient) -> Result<FailedJobsView, AppError> {
    let failed_jobs = db
        .query_cached(
            "SELECT a.id, a.job_id, a.jgraph_id, a.worker_id, a.completed_at,
                a.max_runtime_m, a.max_memory_mb,
                a.runtime_ms, a.memory_peak_bytes, a.failure_reason,
                a.stdout_zst_path, a.stderr_zst_path, a.stderr_tail,
                j.label as job_label, j.bin, j.split,
                g.label as jgraph_label, g.context,
                w.hostname as worker_hostname
              FROM job_attempt a
              LEFT JOIN job j ON j.id = a.job_id
              LEFT JOIN jgraph g ON g.id = a.jgraph_id
              LEFT JOIN worker w ON w.id = a.worker_id
             WHERE success = FALSE
               AND j.state = 'failed'
             ORDER BY completed_at DESC
             LIMIT 100",
            &[],
        )
        .await?
        .into_iter()
        .map(|row| {
            Ok::<_, AppError>(FailedJobRow {
                attempt_id: row.try_get("id")?,
                job_id: row.try_get("job_id")?,
                _jgraph_id: row.try_get("jgraph_id")?,
                _bin: row.try_get("bin")?,
                _split: row.try_get("split")?,
                label: row.try_get("job_label")?,
                jgraph_label: row.try_get("jgraph_label")?,
                context: row.try_get("context")?,
                failed_at: row.try_get("completed_at")?,
                failure_reason: row
                    .try_get::<_, Option<serde_json::Value>>("failure_reason")?
                    .and_then(|v| serde_json::from_value(v).ok()),
                max_memory_mb: row.try_get("max_memory_mb")?,
                max_runtime_m: row.try_get("max_runtime_m")?,
                memory_peak_bytes: row.try_get("memory_peak_bytes")?,
                runtime_ms: row.try_get("runtime_ms")?,
                _stdout_zst_path: row.try_get("stdout_zst_path")?,
                _stderr_zst_path: row.try_get("stderr_zst_path")?,
                _stderr_tail: row.try_get("stderr_tail")?,
                _worker_id: row.try_get("worker_id")?,
                worker_hostname: row.try_get("worker_hostname")?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(FailedJobsView {
        top_nav: "jobs",
        failed_jobs,
    })
}

pub struct JobAttemptDetailView {
    attempt_id: Uuid,
    max_memory_mb: i32,
    max_runtime_m: i32,
    memory_peak_bytes: Option<i64>,
    runtime_ms: Option<i64>,
    success: bool,
    _failure_reason: Option<api::object::FailureReason>,
    stdout_zst_path: Option<String>,
    stderr_zst_path: Option<String>,
    stderr_tail: Option<String>,
    _worker_id: Option<Uuid>,
    worker_hostname: Option<String>,
    started_at: DateTime<Utc>,
    completed_at: DateTime<Utc>,
}

impl JobAttemptDetailView {
    fn duration_ms(&self) -> i64 {
        if let Some(runtime_ms) = self.runtime_ms {
            runtime_ms
        } else {
            self.completed_at.timestamp_millis() - self.started_at.timestamp_millis()
        }
    }

    fn outcome(&self) -> String {
        if self.success {
            "Succeeded".to_string()
        } else if let Some(reason) = &self._failure_reason {
            use api::object::FailureReason;
            match reason {
                FailureReason::Unknown(msg) => format!("Failed: {}", msg),
                FailureReason::Canceled => "Canceled".to_string(),
                FailureReason::MemoryExceeded => "Memory exceeded".to_string(),
                FailureReason::RuntimeExceeded => "Runtime exceeded".to_string(),
                FailureReason::NonEmptyStderr => "Non-empty stder".to_string(),
                FailureReason::NonZeroExitCode(code) => format!("Non-zero exit code ({code})"),
                FailureReason::Signal(signal) => format!("Signal received ({signal})"),
                FailureReason::WorkerFault(msg) => format!("Worker couldn't run it: {msg}"),
            }
        } else {
            "Failed (no reason)".to_string()
        }
    }
}

pub enum JobCurrentState {
    WaitingForJgraphToStart,
    Blocked,
    InReadyQueue,
    Running { started_at: DateTime<Utc> },
    Succeeded,
    PermanentlyFailed,
}

#[derive(Template)]
#[template(path = "job/detail.html")]
pub struct JobDetailView {
    top_nav: &'static str,
    job: api::object::Job,
    jgraph_label: String,
    context: String,
    parent_job_label: Option<String>,
    attempts: Vec<JobAttemptDetailView>,
    current_state: JobCurrentState,
}

pub async fn detail(db: &impl GenericClient, job_id: Uuid) -> Result<JobDetailView, AppError> {
    let job_row = db
        .query_opt_cached(
            "SELECT j.id, j.jgraph_id, j.parent_job_id, j.state, j.uid, j.label, j.split, j.bin, j.image,
                j.max_memory_mb, j.max_runtime_m, j.next_max_memory_mb, j.next_max_runtime_m, j.max_reaps, j.max_retries,
                j.reaps_remaining, j.retries_remaining, j.last_runtime_ms, j.created_at, j.completed_at,
                g.label as jgraph_label, g.context,
                p.label as parent_job_label
              FROM job j
              LEFT JOIN jgraph g on g.id = j.jgraph_id
              LEFT JOIN job p on p.id = j.parent_job_id
             WHERE j.id = $1",
            &[&job_id],
        )
        .await?
        .ok_or(AppError::NotFound)?;

    let job = crate::repo::query::row_to_job(&job_row)?;

    let attempts = db
        .query_cached(
            "SELECT a.id, a.worker_id, a.started_at, a.completed_at, a.success,
                a.max_runtime_m, a.max_memory_mb,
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
                _failure_reason: row
                    .try_get::<_, Option<serde_json::Value>>("failure_reason")?
                    .and_then(|v| serde_json::from_value(v).ok()),
                max_memory_mb: row.try_get("max_memory_mb")?,
                max_runtime_m: row.try_get("max_runtime_m")?,
                memory_peak_bytes: row.try_get("memory_peak_bytes")?,
                runtime_ms: row.try_get("runtime_ms")?,
                stdout_zst_path: row.try_get("stdout_zst_path")?,
                stderr_zst_path: row.try_get("stderr_zst_path")?,
                stderr_tail: row.try_get("stderr_tail")?,
                _worker_id: row.try_get("worker_id")?,
                worker_hostname: row.try_get("worker_hostname")?,
                started_at: row.try_get("started_at")?,
                completed_at: row.try_get("completed_at")?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let jgraph = crate::repo::query::get_jgraph(db, job.jgraph_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let running_job =
        crate::repo::query::running_job::get_running_job_by_job_id(db, job.id).await?;

    // Reason about the current state of the job to show at the bottom of the timeline
    let current_state = match job.state {
        api::object::JobState::Blocked => JobCurrentState::Blocked,
        api::object::JobState::Ready => {
            if matches!(jgraph.state, api::object::JgraphState::Running) {
                JobCurrentState::InReadyQueue
            } else {
                JobCurrentState::WaitingForJgraphToStart
            }
        }
        api::object::JobState::Running => running_job
            .map(|r| JobCurrentState::Running {
                started_at: r.started_at,
            })
            .unwrap_or(JobCurrentState::PermanentlyFailed),
        api::object::JobState::Succeeded => JobCurrentState::Succeeded,
        api::object::JobState::Failed => JobCurrentState::PermanentlyFailed,
    };

    Ok(JobDetailView {
        top_nav: "jobs",
        job,
        jgraph_label: job_row.try_get("jgraph_label")?,
        context: job_row.try_get("context")?,
        parent_job_label: job_row.try_get("parent_job_label")?,
        attempts,
        current_state,
    })
}
