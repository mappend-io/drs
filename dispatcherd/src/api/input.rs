use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Deserialize, Clone, Hash, Serialize)]
pub struct JgraphCreate {
    pub idempotency_token: Uuid,
    pub context: Option<String>,
    pub priority: i64,
    pub defaults: super::object::JgraphDefaults,
    pub start_immediately: bool,
    pub jgraph: jgraph::Jgraph,

    /// If supplied, a jgraph will be created for each entry in the vec, and the
    /// per-instance variables will be applied to the jgraph, overriding any
    /// jgraph-specified variables. If this is empty, one jgraph will be created
    /// and this is ignored.
    pub instance_variables: Vec<BTreeMap<String, String>>,
}

#[derive(Debug, Deserialize, Clone, Hash, Serialize)]
pub struct JgraphCreateBulk {
    #[serde(flatten)]
    base: JgraphCreate,
    // TODO: Strategy: S2 coverage at level, etc.
    // Move this onto server side, don't make the cli too smart.
    // This way we can also use it from the web ui easily.
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct JgraphPause {
    pub immediate: bool,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct JgraphPrioritize {
    pub priority: i64,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct JobTake {
    pub worker_id: Uuid,
    pub max_memory_mb: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum JobReturnOutcome {
    Success,
    Failure(super::object::FailureReason),
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct JobReturn {
    pub id: Uuid,
    pub outcome: JobReturnOutcome,
    pub started_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
    pub actual_memory_b: i64,
    pub actual_runtime_ms: i64,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct WorkerHeartbeat {
    pub worker_id: Uuid,
    pub ephemeral: bool,
    pub hostname: String,
    pub os_version: String,
    pub cpu_total: i64,
    pub memory_total_b: i64,
    pub swap_total_b: i64,
    pub cpu_used_pct: f32, // 0-1
    pub memory_used_b: i64,
    pub swap_used_b: i64,
    pub started_at: DateTime<Utc>,
    pub running_job_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct ContextRemoveFailed {
    /// Only list the failed jgraphs, don't remove them.
    #[serde(default)]
    pub dry_run: bool,
    /// Handle at most this many jgraphs, in label order, so a large context can be worked
    /// through in short requests. No limit if absent.
    #[serde(default)]
    pub limit: Option<i64>,
}
