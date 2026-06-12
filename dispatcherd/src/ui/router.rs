use crate::AppState;
use axum::Router;

pub fn create_router() -> Router<AppState> {
    use super::handlers::*;
    Router::new()
        .nest("/context/", context::router())
        .nest("/jgraph/", jgraph::router())
        .nest("/job/", job::router())
        .nest("/worker/", worker::router())
        .nest("/static/", r#static::router())
        .merge(dashboard::router())
}
