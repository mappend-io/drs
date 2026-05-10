use crate::AppError;
use chrono::Utc;
use deadpool_postgres::GenericClient;

pub struct StoredResponse {
    pub status: i32,
    pub body: Vec<u8>,
}

pub enum IdempotencyCheck {
    Replay(StoredResponse),
    Conflict,
}

pub async fn check_idempotency(
    db: &impl GenericClient,
    key: &str,
    request_hash: &[u8],
) -> Result<Option<IdempotencyCheck>, AppError> {
    let now = Utc::now();
    let stmt = db
        .prepare_cached(
            "SELECT request_hash, response_status, response_body
               FROM idempotency
              WHERE key = $1
                AND expires_at > $2",
        )
        .await?;
    let row = db.query_opt(&stmt, &[&key, &now]).await?;

    match row {
        None => Ok(None),
        Some(row) => {
            if row.get::<_, Vec<u8>>("request_hash") == request_hash {
                Ok(Some(IdempotencyCheck::Replay(StoredResponse {
                    status: row.get("response_status"),
                    body: row.get("response_body"),
                })))
            } else {
                Ok(Some(IdempotencyCheck::Conflict))
            }
        }
    }
}

pub async fn store_idempotency(
    db: &impl GenericClient,
    key: &str,
    request_hash: &[u8],
    status: i32,
    body: &[u8],
    ttl: chrono::Duration,
) -> Result<(), AppError> {
    let now = Utc::now();
    let expires = now + ttl;
    let stmt = db
        .prepare_cached(
            "INSERT INTO idempotency (key, request_hash, response_status, response_body, created_at, expires_at)
                    VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (key) DO UPDATE SET
                request_hash = EXCLUDED.request_hash,
                response_status = EXCLUDED.response_status,
                response_body = EXCLUDED.response_body,
                created_at = EXCLUDED.created_at,
                expires_at = EXCLUDED.expires_at",
        )
        .await?;

    db.execute(
        &stmt,
        &[&key, &request_hash, &status, &body, &now, &expires],
    )
    .await?;
    Ok(())
}

// Result of an idempotenty operation that might/might not have run
#[derive(Debug)]
pub enum IdempotencyResult {
    // It already ran, replay it
    Replayed { status: i32, body: Vec<u8> },
    // The key was reused but the request was different, client problem
    Conflict,
}

// Delete expired idempotency records
pub async fn expire_idempotency_records(db: &impl GenericClient) -> Result<u64, AppError> {
    let stmt = db
        .prepare_cached("DELETE FROM idempotency WHERE expires_at <= $1")
        .await?;
    let n = db.execute(&stmt, &[&Utc::now()]).await?;
    Ok(n)
}
