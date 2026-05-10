use crate::{AppError, api};
use deadpool_postgres::GenericClient;
use tokio_postgres::Row;
use uuid::Uuid;

fn row_to_context(row: &Row) -> Result<api::object::Context, AppError> {
    Ok(api::object::Context {
        id: row.try_get("id")?,
        label: row.try_get("label")?,
        created_at: row.try_get("created_at")?,
    })
}

pub async fn get_contexts(db: &impl GenericClient) -> Result<Vec<api::object::Context>, AppError> {
    let stmt = db
        .prepare_cached(
            "SELECT id, label, created_at
               FROM context
              ORDER BY id DESC",
        )
        .await?;
    db.query(&stmt, &[])
        .await?
        .iter()
        .map(row_to_context)
        .collect::<Result<Vec<_>, _>>()
}

pub async fn get_context(
    db: &impl GenericClient,
    id: Uuid,
) -> Result<Option<api::object::Context>, AppError> {
    let stmt = db
        .prepare_cached(
            "SELECT id, label, created_at
               FROM context
              WHERE id = $1",
        )
        .await?;
    db.query_opt(&stmt, &[&id])
        .await?
        .as_ref()
        .map(row_to_context)
        .transpose()
}
