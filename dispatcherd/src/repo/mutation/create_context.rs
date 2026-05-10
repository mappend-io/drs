use crate::{AppError, api};
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub async fn create_context(
    db: &impl GenericClient,
    id: Uuid,
    input: api::input::ContextCreate,
) -> Result<api::object::Context, AppError> {
    let stmt = db
        .prepare_cached(
            "INSERT INTO context (id, label, created_at)
             VALUES ($1, $2, now())
             RETURNING id, label, created_at",
        )
        .await?;
    let row = db.query_one(&stmt, &[&id, &input.label]).await?;
    Ok(api::object::Context {
        id: row.get("id"),
        label: row.get("label"),
        created_at: row.get("created_at"),
    })
}
