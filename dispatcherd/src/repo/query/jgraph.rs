use crate::api::object::JgraphDefaults;
use crate::{AppError, api};
use deadpool_postgres::GenericClient;
use tokio_postgres::Row;
use uuid::Uuid;

fn row_to_jgraph(row: &Row) -> Result<api::object::Jgraph, AppError> {
    Ok(api::object::Jgraph {
        id: row.try_get("id")?,
        context: row.try_get("context")?,
        state: row.try_get("state")?,
        label: row.try_get("label")?,
        priority: row.try_get("priority")?,
        defaults: JgraphDefaults {
            image: row.try_get("default_image")?,
            max_memory_mb: row.try_get("default_max_memory_mb")?,
            max_runtime_m: row.try_get("default_max_runtime_m")?,
            max_retries: row.try_get("default_max_retries")?,
            max_job_reaps: row.try_get("max_job_reaps")?,
        },
        created_at: row.try_get("created_at")?,
        completed_at: row.try_get("completed_at")?,
    })
}

pub async fn get_jgraphs(db: &impl GenericClient) -> Result<Vec<api::object::Jgraph>, AppError> {
    let stmt = db
        .prepare_cached(
            "SELECT id, context, state, label, priority, default_image, default_max_memory_mb, default_max_runtime_m, default_max_retries, max_job_reaps, created_at, completed_at
               FROM jgraph
           ORDER BY id DESC",
        ).await?;
    db.query(&stmt, &[])
        .await?
        .iter()
        .map(row_to_jgraph)
        .collect::<Result<Vec<_>, _>>()
}

pub async fn get_jgraphs_with_context(
    db: &impl GenericClient,
    context: &str,
) -> Result<Vec<api::object::Jgraph>, AppError> {
    let stmt = db
        .prepare_cached(
            "SELECT id, context, state, label, priority, default_image, default_max_memory_mb, default_max_runtime_m, default_max_retries, max_job_reaps, created_at, completed_at
               FROM jgraph
              WHERE context = $1
           ORDER BY id DESC",
        ).await?;
    db.query(&stmt, &[&context])
        .await?
        .iter()
        .map(row_to_jgraph)
        .collect::<Result<Vec<_>, _>>()
}

pub async fn get_jgraph(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<Option<api::object::Jgraph>, AppError> {
    let stmt = db
        .prepare_cached(
            "SELECT id, context, state, label, priority, default_image, default_max_memory_mb, default_max_runtime_m, default_max_retries, max_job_reaps, created_at, completed_at
               FROM jgraph
              WHERE id = $1",
        ).await?;
    db.query_opt(&stmt, &[&id])
        .await?
        .as_ref()
        .map(row_to_jgraph)
        .transpose()
}
