use crate::AppState;
use axum::{Router, response::Redirect, routing::get};

pub fn create_router() -> Router<AppState> {
    use super::handlers::*;
    Router::new()
        .route("/admin", get(|| async { Redirect::permanent("/admin/") }))
        .nest("/admin/", admin::router())
        .nest("/context/", context::router())
        .nest("/jgraph/", jgraph::router())
        .nest("/job/", job::router())
        .nest("/worker/", worker::router())
        .nest("/static/", r#static::router())
        .merge(dashboard::router())
}
