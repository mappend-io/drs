use super::filters;
use crate::api::object::JgraphState;
use crate::repo::{self, DbExt};
use crate::{AppError, api};
use askama::Template;
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Template)]
#[template(path = "jgraph/list.html")]
pub struct JgraphListView {
    pub top_nav: &'static str,
    pub jgraphs: Vec<JgraphWithCounts>,
    pub label_filter: String,
    pub category: String,
    pub context_id: Option<Uuid>,
    pub context_filter_label: Option<String>,
}

fn default_limit() -> i64 {
    100
}

#[derive(Deserialize)]
pub struct ListParams {
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub context_id: Option<Uuid>,
}

pub async fn list(
    db: &impl GenericClient,
    params: &ListParams,
    category: &str,
) -> Result<JgraphListView, AppError> {
    let jgraphs = get_jgraphs_with_counts(db, &params, category).await?;
    let context_filter_label = match params.context_id {
        Some(context_id) => Some(
            repo::query::get_context(db, context_id)
                .await?
                .ok_or(AppError::NotFound)?
                .label,
        ),
        None => None,
    };

    Ok(JgraphListView {
        top_nav: "jgraphs",
        category: category.to_string(),
        jgraphs,
        label_filter: params.label.clone(),
        context_id: params.context_id,
        context_filter_label,
    })
}

#[derive(Template)]
#[template(path = "jgraph/detail.html")]
pub struct JgraphDetailView {
    pub top_nav: &'static str,
    pub jgraph: api::object::Jgraph,
    pub context_label: Option<String>,
    pub jobs_ready: Vec<api::object::Job>,
    pub jobs_running: Vec<api::object::Job>,
    pub jobs_blocked: Vec<api::object::Job>,
    pub jobs_failed: Vec<api::object::Job>,
    pub jobs_succeeded: Vec<api::object::Job>,
}

impl JgraphDetailView {
    fn jobs_total(&self) -> usize {
        self.jobs_ready.len()
            + self.jobs_running.len()
            + self.jobs_blocked.len()
            + self.jobs_failed.len()
            + self.jobs_succeeded.len()
    }
}

pub async fn detail(
    db: &impl GenericClient,
    jgraph_id: Uuid,
) -> Result<JgraphDetailView, AppError> {
    let jgraph = repo::query::get_jgraph(db, jgraph_id)
        .await?
        .ok_or(AppError::NotFound)?;

    let jobs = repo::query::get_jobs_for_jgraph(db, jgraph_id).await?;

    let context_label = match jgraph.context_id {
        Some(context_id) => Some(
            repo::query::get_context(db, context_id)
                .await?
                .ok_or(AppError::NotFound)?
                .label,
        ),
        None => None,
    };

    let mut jobs_ready = vec![];
    let mut jobs_blocked = vec![];
    let mut jobs_running = vec![];
    let mut jobs_failed = vec![];
    let mut jobs_succeeded = vec![];

    for job in &jobs {
        match job.state {
            api::object::JobState::Ready => jobs_ready.push(job.clone()),
            api::object::JobState::Blocked => jobs_blocked.push(job.clone()),
            api::object::JobState::Running => jobs_running.push(job.clone()),
            api::object::JobState::Failed => jobs_failed.push(job.clone()),
            api::object::JobState::Succeeded => jobs_succeeded.push(job.clone()),
        }
    }

    Ok(JgraphDetailView {
        top_nav: "jgraphs",
        jgraph,
        context_label,
        jobs_ready,
        jobs_running,
        jobs_blocked,
        jobs_failed,
        jobs_succeeded,
    })
}

pub struct JgraphWithCounts {
    pub id: Uuid,
    pub context_id: Option<Uuid>,
    pub context_label: Option<String>,
    pub label: String,
    pub state: api::object::JgraphState,
    pub priority: i64,
    pub created_at: DateTime<Utc>,
    pub ready: i64,
    pub running: i64,
    pub blocked: i64,
    pub failed: i64,
    pub succeeded: i64,
}

pub struct JgraphProgress {
    pub kind: ProgressKind,
    pub percent: i64,
}

pub enum ProgressKind {
    Succeeded,
    Failed,
    Idle,
    Running,
}

impl JgraphWithCounts {
    pub fn progress(&self) -> JgraphProgress {
        let total = self.ready + self.running + self.blocked + self.failed + self.succeeded;
        if total == 0 {
            return JgraphProgress {
                kind: ProgressKind::Idle,
                percent: 100,
            };
        }

        match self.state {
            JgraphState::Succeeded => JgraphProgress {
                kind: ProgressKind::Succeeded,
                percent: 100,
            },
            JgraphState::Failed | JgraphState::Failing => JgraphProgress {
                kind: ProgressKind::Failed,
                percent: ((self.succeeded + self.failed) as f64 / total as f64 * 100.0) as i64,
            },
            _ => {
                if self.running > 0 {
                    JgraphProgress {
                        kind: ProgressKind::Running,
                        percent: (self.succeeded as f64 / total as f64 * 100.0) as i64,
                    }
                } else {
                    JgraphProgress {
                        kind: ProgressKind::Idle,
                        percent: (self.succeeded as f64 / total as f64 * 100.0) as i64,
                    }
                }
            }
        }
    }
}

// See view `jgraph_table_rows`
fn jgraph_table_rows_row_to_jgraph_with_counts(
    row: &tokio_postgres::Row,
) -> Result<JgraphWithCounts, AppError> {
    Ok(JgraphWithCounts {
        id: row.try_get("id")?,
        context_id: row.try_get("context_id")?,
        context_label: row.try_get("context_label")?,
        label: row.try_get("label")?,
        state: row.try_get("state")?,
        priority: row.try_get("priority")?,
        created_at: row.try_get("created_at")?,
        ready: row.try_get("ready")?,
        running: row.try_get("running")?,
        blocked: row.try_get("blocked")?,
        failed: row.try_get("failed")?,
        succeeded: row.try_get("succeeded")?,
    })
}

pub async fn get_jgraphs_with_counts(
    db: &impl GenericClient,
    params: &ListParams,
    category: &str,
) -> Result<Vec<JgraphWithCounts>, AppError> {
    let filter = if params.label.is_empty() {
        "%".to_string()
    } else {
        format!("%{}%", params.label)
    };

    use api::object::JgraphState;
    let states: Option<Vec<JgraphState>> = match category {
        "active" => Some(vec![
            JgraphState::Running,
            JgraphState::Pausing,
            JgraphState::Failing,
            JgraphState::Paused,
        ]),
        "succeeded" => Some(vec![JgraphState::Succeeded]),
        "failed" => Some(vec![JgraphState::Failed]),
        _ => None, // "all": no filter
    };

    db.query_cached(
        "SELECT * FROM ui_jgraph_table_rows
          WHERE ($1::text IS NULL OR label ILIKE $1)
            AND ($2::jgraph_state[] IS NULL OR state = ANY($2))
            AND ($3::uuid IS NULL OR context_id = $3)
          ORDER BY priority DESC, id ASC
          LIMIT $4",
        &[&filter, &states, &params.context_id, &params.limit],
    )
    .await?
    .iter()
    .map(jgraph_table_rows_row_to_jgraph_with_counts)
    .collect()
}

#[derive(Template)]
#[template(path = "jgraph/partials/row.html")]
pub struct JgraphRowPartial {
    pub jgraph: JgraphWithCounts,
}

pub async fn jgraph_row(db: &impl GenericClient, id: Uuid) -> Result<JgraphRowPartial, AppError> {
    let row = db
        .query_one(
            "SELECT * FROM ui_jgraph_table_rows
          WHERE id = $1",
            &[&id],
        )
        .await?;
    let jgraph = jgraph_table_rows_row_to_jgraph_with_counts(&row)?;
    Ok(JgraphRowPartial { jgraph })
}
