use crate::{AppError, AppState};
use askama::Template;
use axum::{
    Router,
    extract::{Path, State},
    response::{Html, IntoResponse},
    routing::{delete, get},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list))
        .route("/{id}/destroy_row", delete(destroy_context_row))
}

pub async fn list(State(app_state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let view = crate::ui::views::context::list(app_state).await?;
    Ok(Html(view.render()?))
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
