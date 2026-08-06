use super::filters;
use crate::api::object::JgraphState;
use crate::repo::{self, DbExt};
use crate::{AppError, api};
use askama::Template;
use chrono::{DateTime, Utc};
use deadpool_postgres::GenericClient;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use uuid::Uuid;

#[derive(Template)]
#[template(path = "jgraph/list.html")]
pub struct JgraphListView {
    pub top_nav: &'static str,
    pub jgraphs: Vec<JgraphWithCounts>,
    pub label_filter: String,
    pub category: String,
    pub context_filter: Option<String>,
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
    pub context: Option<String>,
}

pub async fn list(
    db: &impl GenericClient,
    params: &ListParams,
    category: &str,
) -> Result<JgraphListView, AppError> {
    let jgraphs = get_jgraphs_with_counts(db, params, category).await?;

    Ok(JgraphListView {
        top_nav: "jgraphs",
        category: category.to_string(),
        jgraphs,
        label_filter: params.label.clone(),
        context_filter: params.context.clone(),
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

#[derive(Clone, Serialize)]
struct DagNode {
    id: Uuid,
    label: String,
    state: String,
}

#[derive(Clone, Serialize)]
struct DagEdge {
    from: Uuid,
    to: Uuid,
}

#[derive(Clone, Serialize)]
struct DagData {
    nodes: Vec<DagNode>,
    edges: Vec<DagEdge>,
}

#[derive(Template)]
#[template(path = "jgraph/dag.html")]
pub struct JgraphDagView {
    pub top_nav: &'static str,
    pub jgraph: api::object::Jgraph,
    pub dag_json: String,
}

// Remove redundant edges to clean up graph presentation
fn transitive_reduction(edges: &[DagEdge]) -> Vec<DagEdge> {
    // Build adjacency list
    let mut children: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for e in edges {
        children.entry(e.from).or_default().push(e.to);
    }

    edges
        .iter()
        .filter(|edge| {
            // BFS from edge.from, but skip the direct edge to edge.to
            let mut visited = HashSet::new();
            let mut queue = VecDeque::new();

            for &child in children.get(&edge.from).unwrap_or(&vec![]) {
                if child != edge.to {
                    queue.push_back(child);
                    visited.insert(child);
                }
            }

            while let Some(node) = queue.pop_front() {
                if node == edge.to {
                    // Reachable without the direct edge, it's redundant
                    return false;
                }
                for &child in children.get(&node).unwrap_or(&vec![]) {
                    if visited.insert(child) {
                        queue.push_back(child);
                    }
                }
            }

            // The node is not reachable any other way, so keep it
            true
        })
        .cloned()
        .collect()
}

pub async fn dag(db: &impl GenericClient, jgraph_id: Uuid) -> Result<JgraphDagView, AppError> {
    let jgraph = repo::query::get_jgraph(db, jgraph_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let jobs = repo::query::get_jobs_for_jgraph(db, jgraph_id).await?;
    let deps = repo::query::get_job_dependencies_for_jgraph(db, jgraph_id).await?;

    let nodes: Vec<DagNode> = jobs
        .iter()
        .map(|j| DagNode {
            id: j.id,
            label: j.label.clone(),
            state: j.state.to_string(),
        })
        .collect();

    let edges: Vec<DagEdge> = deps
        .iter()
        .map(|d| DagEdge {
            from: d.depends_on_job_id,
            to: d.job_id,
        })
        .collect();

    // HACK: We have a problem of way too many redundant edges.
    // For now, eliminate them here to make the visual clearer.
    // But fix them in the source to clean them up properly.
    // And remove this, to make them apparent if they resurface.
    let edges = transitive_reduction(&edges);

    let dag_json = serde_json::to_string(&DagData { nodes, edges })?;
    Ok(JgraphDagView {
        top_nav: "jgraphs",
        jgraph,
        dag_json,
    })
}

pub struct JgraphWithCounts {
    pub id: Uuid,
    pub context: String,
    pub label: String,
    pub state: api::object::JgraphState,
    pub priority: i64,
    pub _created_at: DateTime<Utc>,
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
        context: row.try_get("context")?,
        label: row.try_get("label")?,
        state: row.try_get("state")?,
        priority: row.try_get("priority")?,
        _created_at: row.try_get("created_at")?,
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
        "running" => Some(vec![
            JgraphState::Running,
            JgraphState::Pausing,
            JgraphState::Failing,
        ]),
        "paused" => Some(vec![JgraphState::Paused]),
        "succeeded" => Some(vec![JgraphState::Succeeded]),
        "failed" => Some(vec![JgraphState::Failed]),
        _ => None, // "all": no filter
    };

    // This is clumsy but it does a quick select to get the ids of the jgraphs
    // we'll show first, then do the expensive job counts on just those
    db.query_cached(
        "SELECT ids.*, v.ready, v.running, v.blocked, v.failed, v.succeeded
          FROM (
            SELECT id, context, label, state, priority, created_at
              FROM jgraph
             WHERE ($1::text IS NULL OR label ILIKE $1)
               AND ($2::jgraph_state[] IS NULL OR state = ANY($2))
               AND ($3::text IS NULL OR context = $3)
             ORDER BY priority DESC, id ASC
             LIMIT $4
          ) AS ids
          CROSS JOIN LATERAL (
            SELECT
                COUNT(*) FILTER (WHERE state = 'ready') as ready,
                COUNT(*) FILTER (WHERE state = 'running') as running,
                COUNT(*) FILTER (WHERE state = 'blocked') as blocked,
                COUNT(*) FILTER (WHERE state = 'failed') as failed,
                COUNT(*) FILTER (WHERE state = 'succeeded') as succeeded
            FROM job j
            WHERE j.jgraph_id = ids.id
          ) v
          ORDER BY ids.priority DESC, ids.id ASC",
        &[&filter, &states, &params.context, &params.limit],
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
