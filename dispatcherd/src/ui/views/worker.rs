use super::filters;
use crate::repo::DbExt;
use crate::{AppError, AppState, api, repo};
use askama::Template;
use uuid::Uuid;

#[derive(Template)]
#[template(path = "worker/list.html")]
pub struct WorkerListView {
    pub workers: Vec<api::object::Worker>,
}

pub async fn list(app_state: AppState) -> Result<WorkerListView, AppError> {
    let db = app_state.db_pool.get().await?;

    let workers = db
        .query_cached(
            "SELECT id, ephemeral, hostname, os_version, cpu_total, memory_total_b,
                    swap_total_b, cpu_used_pct, memory_used_b, swap_used_b,
                    started_at, first_heartbeat_at, last_heartbeat_at
               FROM worker w
              ORDER BY hostname ASC",
            &[],
        )
        .await?
        .iter()
        .map(|row| {
            Ok(api::object::Worker {
                id: row.try_get("id")?,
                ephemeral: row.try_get("ephemeral")?,
                hostname: row.try_get("hostname")?,
                os_version: row.try_get("os_version")?,
                cpu_total: row.try_get("cpu_total")?,
                memory_total_b: row.try_get("memory_total_b")?,
                swap_total_b: row.try_get("swap_total_b")?,
                cpu_used_pct: row.try_get("cpu_used_pct")?,
                memory_used_b: row.try_get("memory_used_b")?,
                swap_used_b: row.try_get("swap_used_b")?,
                started_at: row.try_get("started_at")?,
                first_heartbeat_at: row.try_get("first_heartbeat_at")?,
                last_heartbeat_at: row.try_get("last_heartbeat_at")?,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;

    Ok(WorkerListView { workers })
}

#[derive(Template)]
#[template(path = "context/detail.html")]
pub struct ContextDetailView {
    pub _context: api::object::Context,
}

pub async fn _detail(app_state: AppState, context_id: Uuid) -> Result<ContextDetailView, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let context = repo::query::get_context(&tx, context_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(ContextDetailView { _context: context })
}
