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
pub struct ContextPrioritize {
    pub affected_jgraph_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct WorkerHeartbeat {
    pub canceled_running_job_ids: Vec<Uuid>,
}
