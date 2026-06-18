use crate::{AppError, AppState};
use askama::Template;
use axum::{
    Router,
    extract::{Path, Query, State},
    response::{Html, IntoResponse, Redirect},
    routing::get,
};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(Redirect::to("/job/running")))
        .route("/running", get(running_jobs))
        .route("/ready", get(ready_jobs))
        .route("/retried", get(retried_jobs))
        .route("/failed", get(failed_jobs))
        .route("/{id}", get(job_detail))
        .route("/{id}/attempt/{attempt_id}/stdout.txt", get(attempt_stdout))
        .route("/{id}/attempt/{attempt_id}/stderr.txt", get(attempt_stderr))
}

pub async fn ready_jobs(
    State(app_state): State<AppState>,
    Query(params): Query<crate::ui::views::job::ListParams>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::job::ready_jobs(&tx, &params).await?;
    Ok(Html(view.render()?))
}

pub async fn running_jobs(
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::job::running_jobs(&tx).await?;
    Ok(Html(view.render()?))
}

pub async fn retried_jobs(
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::job::retried_jobs(&tx).await?;
    Ok(Html(view.render()?))
}

pub async fn failed_jobs(State(app_state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::job::failed_jobs(&tx).await?;
    Ok(Html(view.render()?))
}

pub async fn job_detail(
    State(app_state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::job::detail(&tx, id).await?;
    Ok(Html(view.render()?))
}

pub async fn attempt_stdout(
    State(app_state): State<AppState>,
    Path((_job_id, attempt_id)): Path<(Uuid, Uuid)>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let attempt = crate::repo::query::get_job_attempt(&tx, attempt_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let path = attempt.stdout_zst_path.ok_or(AppError::NotFound)?;
    let log = app_state.log_store.read_uncompressed(&path).await?;
    Ok(([(axum::http::header::CONTENT_TYPE, "text/plain")], log))
}

pub async fn attempt_stderr(
    State(app_state): State<AppState>,
    Path((_job_id, attempt_id)): Path<(Uuid, Uuid)>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let attempt = crate::repo::query::get_job_attempt(&tx, attempt_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let path = attempt.stderr_zst_path.ok_or(AppError::NotFound)?;
    let log = app_state.log_store.read_uncompressed(&path).await?;
    Ok(([(axum::http::header::CONTENT_TYPE, "text/plain")], log))
}
