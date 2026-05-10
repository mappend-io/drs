use anyhow::Result;
use dispatcherd::api;
use std::path::Path;
use tokio_util::sync::CancellationToken;

pub mod podman;

pub use podman::PodmanExecutor;

pub struct ExecutionResult {
    pub outcome: api::input::JobReturnOutcome,
    pub stdout: String,
    pub stderr: String,
    pub max_mem_bytes_used: i64,
    pub runtime_ms: i64,
}

pub trait Executor {
    async fn run(
        &self,
        job: &api::object::RunningJob,
        work_dir: &Path,
        cancel: CancellationToken,
    ) -> Result<ExecutionResult>;
}
