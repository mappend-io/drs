use crate::{AppError, AppState};
use askama::Template;
use axum::{
    Router,
    extract::State,
    response::{Html, IntoResponse},
    routing::get,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(index))
        .route("/snapshot.json", get(snapshot))
}

pub async fn index(State(app_state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let view = crate::ui::views::dashboard::index(app_state).await?;
    Ok(Html(view.render()?))
}

pub async fn snapshot(State(app_state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let snapshot = crate::ui::views::dashboard::snapshot(app_state).await?;
    Ok(axum::Json(snapshot))
}
