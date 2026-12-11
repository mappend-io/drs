use chrono::{DateTime, Utc};
use postgres_types::{FromSql, ToSql};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(
    Copy, Clone, Debug, Deserialize, Eq, PartialEq, Serialize, strum_macros::Display, ToSql, FromSql,
)]
#[postgres(name = "jgraph_state", rename_all = "snake_case")]
pub enum JgraphState {
    Running,
    Pausing,
    Paused,
    Failing,
    Failed,
    Succeeded,
}

impl JgraphState {
    pub fn terminal(&self) -> bool {
        matches!(self, JgraphState::Succeeded | JgraphState::Failed)
    }
}

#[derive(Clone, Debug, Deserialize, Hash, Serialize)]
pub struct JgraphDefaults {
    pub image: String,
    pub max_memory_mb: i32,
    pub max_runtime_m: i32,
    pub max_retries: i32,
    pub max_job_reaps: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Jgraph {
    pub id: Uuid,
    pub context: String,
    pub state: JgraphState,
    pub label: String,
    pub priority: i64,
    pub defaults: JgraphDefaults,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(
    Copy, Clone, Debug, Deserialize, Eq, PartialEq, Serialize, strum_macros::Display, ToSql, FromSql,
)]
#[postgres(name = "job_state", rename_all = "snake_case")]
pub enum JobState {
    Ready,
    Blocked,
    Running,
    Failed,
    Succeeded,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Job {
    pub id: Uuid,
    pub jgraph_id: Uuid,
    pub parent_job_id: Option<Uuid>,
    pub state: JobState,
    pub uid: String,
    pub label: String,
    pub split: bool,
    pub bin: String,
    pub image: String,
    pub max_memory_mb: i32,
    pub max_runtime_m: i32,
    pub next_max_memory_mb: i32,
    pub next_max_runtime_m: i32,
    pub max_reaps: i32,
    pub max_retries: i32,
    pub reaps_remaining: i32,
    pub retries_remaining: i32,
    pub last_runtime_ms: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(
    Copy, Clone, Debug, Deserialize, Eq, PartialEq, Serialize, strum_macros::Display, ToSql, FromSql,
)]
#[postgres(name = "job_dependency_kind", rename_all = "lowercase")]
pub enum JobDependencyKind {
    After,
    AfterOk,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct JobDependency {
    pub job_id: Uuid,
    pub depends_on_job_id: Uuid,
    pub kind: JobDependencyKind,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ReadyJob {
    pub job_id: Uuid,
    pub jgraph_id: Uuid,
    pub priority: i64,
    pub queued_at: DateTime<Utc>,
    pub image: String,
    pub bin: String,
    pub split: bool,
    pub max_memory_mb: i32,
    pub max_runtime_m: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RunningJob {
    pub id: Uuid,
    pub job_id: Uuid,
    pub jgraph_id: Uuid,
    pub worker_id: Uuid,
    pub last_heartbeat_at: DateTime<Utc>,
    pub started_at: DateTime<Utc>,
    pub image: String,
    pub bin: String,
    pub split: bool,
    pub max_memory_mb: i32,
    pub max_runtime_m: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub enum FailureReason {
    Unknown(String),
    NonZeroExitCode(i32),
    MemoryExceeded,
    RuntimeExceeded,
    Signal(i32),
    NonEmptyStderr,
    Canceled,
    /// The worker couldn't run the job: its image couldn't be pulled, or its container couldn't
    /// be started. The job's code never ran, so this uses one of the job's reaps, not a retry.
    WorkerFault(String),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct JobAttempt {
    pub id: Uuid,
    pub job_id: Uuid,
    pub jgraph_id: Uuid,
    pub worker_id: Uuid,
    pub started_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
    pub success: bool,
    pub runtime_ms: Option<i64>,
    pub memory_peak_bytes: Option<i64>,
    pub failure_reason: Option<FailureReason>,
    pub stdout_zst_path: Option<String>,
    pub stderr_zst_path: Option<String>,
    pub stderr_tail: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Worker {
    pub id: Uuid,
    pub ephemeral: bool,
    pub hostname: Option<String>,
    pub os_version: Option<String>,
    pub cpu_total: Option<i64>,
    pub memory_total_b: Option<i64>,
    pub swap_total_b: Option<i64>,
    pub cpu_used_pct: Option<f32>,
    pub memory_used_b: Option<i64>,
    pub swap_used_b: Option<i64>,
    pub started_at: DateTime<Utc>,
    pub first_heartbeat_at: DateTime<Utc>,
    pub last_heartbeat_at: DateTime<Utc>,
}
