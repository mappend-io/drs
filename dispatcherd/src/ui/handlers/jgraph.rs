use crate::{AppError, AppState, api};
use askama::Template;
use axum::{
    Router,
    extract::{Form, Path, Query, State},
    response::{Html, IntoResponse, Redirect},
    routing::{delete, get, post},
};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(Redirect::to("/jgraph/all")))
        .route("/all", get(all))
        .route("/running", get(running))
        .route("/paused", get(paused))
        .route("/succeeded", get(succeeded))
        .route("/failed", get(failed))
        .route("/{id}", get(detail))
        .route("/{id}/dag", get(dag))
        .route("/{id}/dag.json", get(dag_json))
        .route("/{id}/dag/states.json", get(dag_states_json))
        .route("/{id}/pause_row", post(pause_jgraph_row))
        .route("/{id}/start_row", post(start_jgraph_row))
        .route("/{id}/bump_priority_up", post(bump_priority_up))
        .route("/{id}/bump_priority_down", post(bump_priority_down))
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

pub async fn running(
    State(app_state): State<AppState>,
    Query(params): Query<crate::ui::views::jgraph::ListParams>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::jgraph::list(&tx, &params, "running").await?;
    Ok(Html(view.render()?))
}

pub async fn paused(
    State(app_state): State<AppState>,
    Query(params): Query<crate::ui::views::jgraph::ListParams>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::jgraph::list(&tx, &params, "paused").await?;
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

pub async fn dag(
    Path(jgraph_id): Path<Uuid>,
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::jgraph::dag(&tx, jgraph_id).await?;
    Ok(Html(view.render()?))
}

pub async fn dag_json(
    Path(jgraph_id): Path<Uuid>,
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let data = crate::ui::views::jgraph::dag_data(&tx, jgraph_id).await?;
    Ok(axum::Json(data))
}

pub async fn dag_states_json(
    Path(jgraph_id): Path<Uuid>,
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let data = crate::ui::views::jgraph::dag_states(&tx, jgraph_id).await?;
    Ok(axum::Json(data))
}

pub async fn pause_jgraph_row(
    Path(jgraph_id): Path<Uuid>,
    State(app_state): State<AppState>,
    Form(req): Form<api::input::JgraphPause>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    crate::repo::mutation::pause_jgraph(&tx, jgraph_id, req.immediate).await?;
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

#[derive(Debug, serde::Deserialize)]
pub struct BumpPayload {
    #[serde(default)]
    big_step: bool,
}

pub async fn bump_priority_up(
    Path(id): Path<Uuid>,
    State(app_state): State<AppState>,
    Form(payload): Form<BumpPayload>,
) -> Result<String, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let amount = if payload.big_step { 10 } else { 1 };
    let new_priority = crate::repo::mutation::bump_jgraph_priority(&tx, id, amount).await?;
    tx.commit().await?;
    Ok(new_priority.to_string())
}

pub async fn bump_priority_down(
    Path(id): Path<Uuid>,
    State(app_state): State<AppState>,
    Form(payload): Form<BumpPayload>,
) -> Result<String, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let amount = if payload.big_step { 10 } else { 1 };
    let new_priority = crate::repo::mutation::bump_jgraph_priority(&tx, id, -amount).await?;
    tx.commit().await?;
    Ok(new_priority.to_string())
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
