use crate::config::Config;
use anyhow::Result;
use logging::setup_logging;
use worker::{Stopped, Worker};

mod config;
mod executor;
mod health;
mod logging;
mod resource;
mod running_jobs;
mod worker;

/// Exit status when the worker stopped because it can't run jobs (too many worker faults in a
/// row). A deployment can use it to replace the machine rather than restart the worker, e.g.
/// with systemd's `RestartPreventExitStatus=3`.
const CANNOT_RUN_JOBS_EXIT_STATUS: i32 = 3;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    let config = Config::load();
    setup_logging(&config.log_level, config.pretty_log);

    let worker = Worker::new(config).await?;
    if worker.run().await? == Stopped::CannotRunJobs {
        std::process::exit(CANNOT_RUN_JOBS_EXIT_STATUS);
    }
    Ok(())
}
