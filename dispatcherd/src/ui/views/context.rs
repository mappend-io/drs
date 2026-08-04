use super::filters;
use crate::repo::DbExt;
use crate::{AppError, AppState};
use askama::Template;

pub struct ContextListRow {
    pub context: String,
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

    fn id(&self) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut out = String::with_capacity(self.context.len());
        for c in self.context.chars() {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                out.push(c.to_ascii_lowercase());
            } else {
                out.push('-');
            }
        }

        let mut h = DefaultHasher::new();
        out.hash(&mut h);
        format!("{}-{:08x}", out, h.finish() as u32)
    }
}

#[derive(Template)]
#[template(path = "context/list.html")]
pub struct ContextListView {
    pub top_nav: &'static str,
    pub contexts: Vec<ContextListRow>,
}

pub async fn list(app_state: AppState) -> Result<ContextListView, AppError> {
    let db = app_state.db_pool.get().await?;

    let contexts = db
        .query_cached(
            "SELECT g.context,
                COUNT(*) FILTER (WHERE g.state IN ('running')) AS running,
                COUNT(*) FILTER (WHERE g.state IN ('paused', 'pausing')) AS paused,
                COUNT(*) FILTER (WHERE g.state IN ('failed', 'failing')) AS failed,
                COUNT(*) FILTER (WHERE g.state IN ('succeeded')) AS succeeded
               FROM jgraph g
              GROUP BY g.context
              ORDER BY g.context ASC",
            &[],
        )
        .await?
        .iter()
        .map(|row| {
            Ok(ContextListRow {
                context: row.try_get("context")?,
                running: row.try_get("running")?,
                paused: row.try_get("paused")?,
                failed: row.try_get("failed")?,
                succeeded: row.try_get("succeeded")?,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;

    Ok(ContextListView {
        top_nav: "contexts",
        contexts,
    })
}
