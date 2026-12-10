use crate::{AppError, AppState};
use askama::Template;
use axum::{
    Router,
    extract::{Form, State},
    response::{Html, IntoResponse},
    routing::{get, post},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(index))
        .route("/queue", post(set_queue))
        .route("/queue/badge", get(queue_badge))
}

pub async fn index(State(app_state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::admin::index(&tx).await?;
    Ok(Html(view.render()?))
}

#[derive(Debug, serde::Deserialize)]
pub struct SetQueuePayload {
    enabled: bool,
}

pub async fn set_queue(
    State(app_state): State<AppState>,
    Form(payload): Form<SetQueuePayload>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::admin::set_queue_enabled(&tx, payload.enabled).await?;
    tx.commit().await?;
    tracing::info!(
        "Job queue {} from the admin page",
        if payload.enabled {
            "enabled"
        } else {
            "disabled"
        }
    );
    // Tell the navigation bar's badge (on this page) to refresh right away
    Ok(([("HX-Trigger", "queue-changed")], Html(view.render()?)))
}

pub async fn queue_badge(State(app_state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let view = crate::ui::views::admin::queue_badge(&tx).await?;
    Ok(Html(view.render()?))
}
