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
    Ok(JgraphListView {
        top_nav: "jgraphs",
        category: category.to_string(),
        jgraphs,
        label_filter: params.label.clone(),
        context_id: params.context_id,
    })
}

#[derive(Template)]
#[template(path = "jgraph/detail.html")]
pub struct JgraphDetailView {
    pub top_nav: &'static str,
    pub jgraph: api::object::Jgraph,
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
        jobs_ready,
        jobs_running,
        jobs_blocked,
        jobs_failed,
        jobs_succeeded,
    })
}

pub struct PartJobsTableRow {
    pub id: Uuid,
    pub label: String,
    pub _split: bool,
    pub bin: String,
    pub max_memory_mb: i32,
    pub max_runtime_m: i32,
    pub reaps_used: i32,
    pub max_reaps: i32,
    pub retries_used: i32,
    pub max_retries: i32,
}

#[derive(Template)]
#[template(path = "jgraph/partials/jobs_section.html")]
pub struct JobsSectionPartial {
    pub jgraph_id: Uuid,
    pub tabs: Vec<String>,
    pub active_tab: String,
    pub jobs: Vec<PartJobsTableRow>,
}

pub async fn jobs_section_partial(
    db: &impl GenericClient,
    jgraph_id: Uuid,
    active_tab: String,
) -> Result<JobsSectionPartial, AppError> {
    let job_state = match active_tab.as_str() {
        "blocked" => Ok(api::object::JobState::Blocked),
        "ready" => Ok(api::object::JobState::Ready),
        "running" => Ok(api::object::JobState::Running),
        "succeeded" => Ok(api::object::JobState::Succeeded),
        "failed" => Ok(api::object::JobState::Failed),
        _ => Err(AppError::BadRequest("Invalid tab name".into())),
    }?;

    let jobs = db
        .query_cached(
            "SELECT id, label, split, bin, max_memory_mb, max_runtime_m
                   FROM job
                  WHERE jgraph_id = $1
                    AND state = $2
                  ORDER BY id ASC",
            &[&jgraph_id, &job_state],
        )
        .await?
        .into_iter()
        .map(|row| -> Result<_, AppError> {
            Ok(PartJobsTableRow {
                id: row.try_get(0)?,
                label: row.try_get(1)?,
                _split: row.try_get(2)?,
                bin: row.try_get(3)?,
                max_memory_mb: row.try_get(4)?,
                max_runtime_m: row.try_get(5)?,
                reaps_used: 999,   // TODO
                max_reaps: 999,    // TODO
                retries_used: 999, // TODO
                max_retries: 999,  // TODO
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(JobsSectionPartial {
        jgraph_id,
        tabs: vec![
            "blocked".into(),
            "ready".into(),
            "running".into(),
            "succeeded".into(),
            "failed".into(),
        ],
        active_tab,
        jobs,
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
