use crate::{AppError, AppState};
use askama::Template;
use axum::{
    Router,
    extract::{Path, Query, State},
    response::{Html, IntoResponse, Redirect},
    routing::{delete, get, post},
};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(Redirect::to("/jgraph/all")))
        .route("/all", get(all))
        .route("/active", get(active))
        .route("/succeeded", get(succeeded))
        .route("/failed", get(failed))
        .route("/{id}", get(detail))
        .route("/{id}/part_jobs_table/{tab}", get(jobs_section_partial))
        .route("/{id}/pause_row", post(pause_jgraph_row))
        .route("/{id}/start_row", post(start_jgraph_row))
        .route("/{id}/destroy_row", delete(destroy_jgraph_row))
}

pub async fn all(
    State(app_state): State<AppState>,
    Query(params): Query<crate::ui::views::jgraph::ListParams>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::jgraph::list(&tx, &params, "all").await?;
    Ok(Html(view.render()?))
}

pub async fn active(
    State(app_state): State<AppState>,
    Query(params): Query<crate::ui::views::jgraph::ListParams>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::jgraph::list(&tx, &params, "active").await?;
    Ok(Html(view.render()?))
}

pub async fn succeeded(
    State(app_state): State<AppState>,
    Query(params): Query<crate::ui::views::jgraph::ListParams>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::jgraph::list(&tx, &params, "succeeded").await?;
    Ok(Html(view.render()?))
}

pub async fn failed(
    State(app_state): State<AppState>,
    Query(params): Query<crate::ui::views::jgraph::ListParams>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::jgraph::list(&tx, &params, "failed").await?;
    Ok(Html(view.render()?))
}

pub async fn detail(
    Path(jgraph_id): Path<Uuid>,
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::jgraph::detail(&tx, jgraph_id).await?;
    Ok(Html(view.render()?))
}

pub async fn jobs_section_partial(
    Path((jgraph_id, active_tab)): Path<(Uuid, String)>,
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::jgraph::jobs_section_partial(&tx, jgraph_id, active_tab).await?;
    Ok(Html(view.render()?))
}

pub async fn pause_jgraph_row(
    Path(jgraph_id): Path<Uuid>,
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let immediate = false; // TODO from params
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    crate::repo::mutation::pause_jgraph(&tx, jgraph_id, immediate).await?;
    let view = crate::ui::views::jgraph::jgraph_row(&tx, jgraph_id).await?;
    tx.commit().await?;
    Ok(Html(view.render()?))
}

pub async fn start_jgraph_row(
    Path(jgraph_id): Path<Uuid>,
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    crate::repo::mutation::start_jgraph(&tx, jgraph_id).await?;
    let view = crate::ui::views::jgraph::jgraph_row(&tx, jgraph_id).await?;
    tx.commit().await?;
    Ok(Html(view.render()?))
}

pub async fn destroy_jgraph_row(
    Path(jgraph_id): Path<Uuid>,
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    crate::repo::mutation::destroy_jgraph(&tx, jgraph_id).await?;
    tx.commit().await?;
    Ok(axum::http::StatusCode::OK)
}
