use crate::{
    AppState,
    repo::{self, DbExt},
};
use anyhow::Result;
use chrono::Duration;
use tokio_graceful_shutdown::{IntoSubsystem, SubsystemHandle};
use tracing::{error, info};

pub struct Subsystem {
    pub app_state: AppState,
}

impl IntoSubsystem<anyhow::Error> for Subsystem {
    async fn run(self, subsys: &mut SubsystemHandle) -> Result<()> {
        let interval = self.app_state.config.maintenance_interval;

        info!("Maintenance subsystem started");

        loop {
            // Race sleep against shutdown
            tokio::select! {
                _ = subsys.on_shutdown_requested() => break,
                _ = tokio::time::sleep(interval) => {
                    if let Err(e) = self.maintenance().await {
                       error!("Failed to run maintenance: {:?}", e);
                   }
                }
            }
        }

        info!("Maintenance subsystem stopped");

        Ok(())
    }
}

impl Subsystem {
    async fn maintenance(&self) -> Result<()> {
        let jgraph_expiration = Duration::from_std(self.app_state.config.jgraph_expiration)?;
        let orphan_job_timeout = Duration::from_std(self.app_state.config.orphan_job_expiration)?;
        let worker_expiration = Duration::days(365);

        let mut db = self.app_state.db_pool.get().await?;
        let tx = db.transaction().await?;

        // Only one system should run these maintenance mutations at once
        let acquired: bool = tx
            .query_one_cached("SELECT pg_try_advisory_xact_lock(9545713)", &[])
            .await?
            .get(0);

        if !acquired {
            return Ok(());
        }

        let expired_jgraphs =
            repo::mutation::expire_completed_jgraphs(&tx, jgraph_expiration).await?;
        let orphaned_jobs = repo::mutation::expire_orphan_jobs(&tx, orphan_job_timeout).await?;
        let expired_idem_recs = repo::idempotency::expire_idempotency_records(&tx).await?;
        let expired_workers = repo::mutation::expire_old_workers(&tx, worker_expiration).await?;

        if expired_jgraphs + orphaned_jobs + expired_idem_recs + expired_workers > 0 {
            info!(
                "Expired {expired_jgraphs} old jgraphs, {orphaned_jobs} orphaned jobs, {expired_workers} workers, {expired_idem_recs} idempotency records"
            );
        }

        tx.commit().await?;

        Ok(())
    }
}
