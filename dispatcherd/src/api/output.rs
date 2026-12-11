use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct JgraphCreate {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct ContextDelete {
    pub deleted_jgraph_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct ContextRemoveFailed {
    pub dry_run: bool,
    /// Failed jgraphs, sorted by label: removed, or in a dry run, the ones that would be.
    pub removed: Vec<RemovedJgraph>,
    /// Failed jgraphs not in `removed` (beyond the request's limit).
    pub remaining: i64,
    /// Jgraphs still Failing (they have running jobs), which are left in place.
    pub failing_count: i64,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct RemovedJgraph {
    pub id: Uuid,
    pub label: String,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct ContextPrioritize {
    pub affected_jgraph_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct WorkerHeartbeat {
    pub canceled_running_job_ids: Vec<Uuid>,
}
