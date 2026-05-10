use crate::config::Config;
use anyhow::Result;
use logging::setup_logging;
use worker::Worker;

mod config;
mod executor;
mod logging;
mod resource;
mod running_jobs;
mod worker;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    let config = Config::load();
    setup_logging(&config.log_level, config.pretty_log);

    let worker = Worker::new(config).await?;
    worker.run().await
}
