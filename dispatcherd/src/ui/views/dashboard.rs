use crate::repo::DbExt;
use crate::{AppError, AppState};
use askama::Template;
use serde::{Deserialize, Serialize};

#[derive(Template)]
#[template(path = "dashboard/index.html")]
pub struct DashboardIndexView {
    pub top_nav: &'static str,
}

pub async fn index(_app_state: AppState) -> Result<DashboardIndexView, AppError> {
    Ok(DashboardIndexView {
        top_nav: "dashboard",
    })
}

// Note: this is deliberately point-in-time data only. Use prom metrics for anything else.
#[derive(Deserialize, Serialize)]
pub struct DashboardSnapshot {
    jobs_ready: i64,
    jobs_running: i64,
    oldest_ready_job_age_secs: Option<f64>,
    workers_active: i64,
    jobs_completed_rolling_60s: i64,
}

pub async fn snapshot(app_state: AppState) -> Result<DashboardSnapshot, AppError> {
    let db = app_state.db_pool.get().await?;

    let counts = db
        .query_one_cached(
            "SELECT
                (SELECT COUNT(*) FROM ready_job)   AS jobs_ready,
                (SELECT COUNT(*) FROM running_job) AS jobs_running,
                (SELECT COUNT(*) FROM worker WHERE last_heartbeat_at > now() - interval '5 minutes') AS workers_active,
                (SELECT EXTRACT(EPOCH FROM (now() - MIN(queued_at)))::float8 FROM ready_job) AS oldest_ready_job_age_secs,
                (SELECT COUNT(*) FROM job_attempt WHERE completed_at > now() - interval '60 seconds') AS jobs_completed_rolling_60s",
            &[],
        )
        .await?;

    Ok(DashboardSnapshot {
        jobs_ready: counts.try_get("jobs_ready")?,
        jobs_running: counts.try_get("jobs_running")?,
        workers_active: counts.try_get("workers_active")?,
        oldest_ready_job_age_secs: counts.try_get("oldest_ready_job_age_secs")?,
        jobs_completed_rolling_60s: counts.try_get("jobs_completed_rolling_60s")?,
    })
}
