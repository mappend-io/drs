use crate::AppError;
use deadpool_postgres::GenericClient;

pub async fn get_contexts(db: &impl GenericClient) -> Result<Vec<String>, AppError> {
    let stmt = db
        .prepare_cached("SELECT DISTINCT context FROM jgraph ORDER BY context ASC")
        .await?;
    db.query(&stmt, &[])
        .await?
        .iter()
        .map(|row| Ok(row.try_get::<_, String>("context")?))
        .collect::<Result<Vec<_>, _>>()
}
