use crate::repo::DbExt;
use crate::{AppError, AppState, api, repo};
use askama::Template;
use uuid::Uuid;

pub struct ContextListRow {
    pub id: Uuid,
    pub label: String,
    pub running: i64,
    pub paused: i64,
    pub failed: i64,
    pub succeeded: i64,
}

impl ContextListRow {
    fn percent(&self) -> i64 {
        let total = self.running + self.paused + self.failed + self.succeeded;
        ((self.succeeded + self.failed) as f64 / total as f64 * 100.0) as i64
    }
}

#[derive(Template)]
#[template(path = "context/list.html")]
pub struct ContextListView {
    pub contexts: Vec<ContextListRow>,
}

pub async fn list(app_state: AppState) -> Result<ContextListView, AppError> {
    let db = app_state.db_pool.get().await?;

    let contexts = db
        .query_cached(
            "SELECT c.id, c.label,
                    COUNT(*) FILTER (WHERE g.state IN ('running')) AS running,
                    COUNT(*) FILTER (WHERE g.state IN ('paused', 'pausing')) AS paused,
                    COUNT(*) FILTER (WHERE g.state IN ('failed', 'failing')) AS failed,
                    COUNT(*) FILTER (WHERE g.state IN ('succeeded')) AS succeeded
               FROM context c
               LEFT JOIN jgraph g ON g.context_id = c.id
              GROUP BY c.id
              ORDER BY c.label ASC",
            &[],
        )
        .await?
        .iter()
        .map(|row| {
            Ok(ContextListRow {
                id: row.try_get("id")?,
                label: row.try_get("label")?,
                running: row.try_get("running")?,
                paused: row.try_get("paused")?,
                failed: row.try_get("failed")?,
                succeeded: row.try_get("succeeded")?,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;

    Ok(ContextListView { contexts })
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
