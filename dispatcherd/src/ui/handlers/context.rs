use crate::{AppError, AppState, api};
use askama::Template;
use axum::{
    Router,
    extract::{Form, Path, State},
    response::{Html, IntoResponse},
    routing::{delete, get, post},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list))
        .route("/{id}/pause_row", post(pause_context_row))
        .route("/{id}/destroy_row", delete(destroy_context_row))
}

pub async fn list(State(app_state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let view = crate::ui::views::context::list(app_state).await?;
    Ok(Html(view.render()?))
}

pub async fn pause_context_row(
    Path(context): Path<String>,
    State(app_state): State<AppState>,
    Form(req): Form<api::input::JgraphPause>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;

    let jgraphs = crate::repo::query::get_jgraphs_with_context(&tx, &context).await?;
    for jgraph in &jgraphs {
        if jgraph.state.terminal() {
            continue;
        }
        let _ = crate::repo::mutation::pause_jgraph(&tx, jgraph.id, req.immediate).await;
    }

    tx.commit().await?;
    Ok(axum::http::StatusCode::OK)
}

pub async fn destroy_context_row(
    Path(context): Path<String>,
    State(app_state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    crate::repo::mutation::destroy_context(&tx, &context).await?;
    tx.commit().await?;
    Ok(axum::http::StatusCode::OK)
}
