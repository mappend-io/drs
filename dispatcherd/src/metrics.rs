use crate::{AppState, repo};
use anyhow::{Context, Result};
use metrics::gauge;
use metrics_exporter_prometheus::{Matcher, PrometheusBuilder};
use std::time::Duration;
use tokio_graceful_shutdown::{IntoSubsystem, SubsystemHandle};
use tracing::{error, info};

pub struct Subsystem {
    pub app_state: AppState,
}

pub fn init_telemetry() -> Result<()> {
    metrics::describe_histogram!("job_success_duration_seconds", "Duration of successful job");

    let builder = PrometheusBuilder::new()
        .set_buckets_for_metric(
            Matcher::Full("job_duration_seconds".to_string()),
            &[
                0.1, 1.0, 30.0, 60.0, 120.0, 180.0, 240.0, 300.0, 600.0, 900.0, 1800.0, 3600.0,
                7200.0,
            ],
        )
        .unwrap();

    builder
        // TODO: from config
        .with_http_listener(([0, 0, 0, 0], 9000))
        .install()
        .context("Could not install Prometheus recorder")
}

impl IntoSubsystem<anyhow::Error> for Subsystem {
    async fn run(self, subsys: &mut SubsystemHandle) -> Result<()> {
        info!("Metrics subsystem started");

        let interval = Duration::from_secs(10);

        loop {
            // Race sleep against shutdown
            tokio::select! {
                _ = subsys.on_shutdown_requested() => break,
                _ = tokio::time::sleep(interval) => {
                    if let Err(e) = self.snapshot().await {
                       error!("Failed to log status: {:?}", e);
                   }
                }
            }
        }

        info!("Metrics subsystem stopped");

        Ok(())
    }
}

impl Subsystem {
    async fn snapshot(&self) -> Result<()> {
        // TODO: Protect against simultaneous snapshotting with advisory lock
        // TODO: Might also be good to record when it was last done in the db, so we don't do it too often

        let db = self.app_state.db_pool.get().await?;

        gauge!("drs_workers").set(repo::query::get_alive_worker_count(&db).await? as f64);
        gauge!("drs_workers_cpu").set(repo::query::get_alive_worker_cpu_count(&db).await? as f64);
        gauge!("drs_jobs_running").set(repo::query::get_running_job_count(&db).await? as f64);
        gauge!("drs_jobs_ready").set(repo::query::get_ready_job_count(&db).await? as f64);

        //gauge!("dispatcherd_jgraphs_pausing_total").set(cnt_jgraph.pausing as f64);
        //gauge!("dispatcherd_jgraphs_paused_total").set(cnt_jgraph.paused as f64);
        //gauge!("dispatcherd_jgraphs_running_total").set(cnt_jgraph.running as f64);
        //gauge!("dispatcherd_jgraphs_failing_total").set(cnt_jgraph.failing as f64);
        //gauge!("dispatcherd_jgraphs_failed_total").set(cnt_jgraph.failed as f64);
        //gauge!("dispatcherd_jgraphs_succeeded_total").set(cnt_jgraph.succeeded as f64);

        //gauge!("dispatcherd_jobs_blocked_total").set(cnt_job.blocked as f64);
        //gauge!("dispatcherd_jobs_ready_total").set(cnt_job.ready as f64);
        //gauge!("dispatcherd_jobs_running_total").set(cnt_job.running as f64);
        //gauge!("dispatcherd_jobs_failed_total").set(cnt_job.failed as f64);
        //gauge!("dispatcherd_jobs_succeeded_total").set(cnt_job.succeeded as f64//);

        // TODO: also read counters for job by mem bin
        // For each one, set the gauges
        //gauge!("ready_jobs", "mem_bin" => "small").set(current_depth);

        Ok(())
    }
}
