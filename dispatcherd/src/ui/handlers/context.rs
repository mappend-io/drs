use crate::{AppError, AppState};
use askama::Template;
use axum::{
    Router,
    extract::State,
    response::{Html, IntoResponse},
    routing::get,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(list))
}

pub async fn list(State(app_state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let view = crate::ui::views::context::list(app_state).await?;
    Ok(Html(view.render()?))
}
