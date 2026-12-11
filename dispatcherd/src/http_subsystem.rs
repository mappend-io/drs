use crate::AppState;
use crate::handlers::*;
//use crate::http_metrics;
use anyhow::{Context, Result};
use axum::{
    Router,
    routing::{delete, get, post},
};
use tokio_graceful_shutdown::{IntoSubsystem, SubsystemHandle};
use tower_http::trace::TraceLayer;
use tracing::info;

pub struct Subsystem {
    pub app_state: AppState,
}

impl IntoSubsystem<anyhow::Error> for Subsystem {
    async fn run(self, subsys: &mut SubsystemHandle) -> Result<()> {
        let context_routes = Router::new()
            .route("/", get(get_contexts))
            .route("/{id}", get(get_context))
            .route("/{id}/start", post(start_context))
            .route("/{id}/pause", post(pause_context))
            .route("/{id}/prioritize", post(prioritize_context))
            .route("/{id}/remove_failed", post(remove_failed_context))
            .route("/{id}", delete(delete_context));

        let jgraph_routes = Router::new()
            .merge(
                Router::new()
                    .route("/", post(create_jgraph))
                    .layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024)),
            )
            //.get(get_jgraphs))
            .route("/{id}", get(get_jgraph))
            .route("/{id}/prioritize", post(prioritize_jgraph))
            .route("/{id}/pause", post(pause_jgraph))
            .route("/{id}/start", post(start_jgraph))
            .route("/{id}", delete(delete_jgraph));

        let queue_routes = Router::new().route("/take", post(take_job));

        let attempt_routes = Router::new().merge(
            Router::new()
                .route("/{id}/return", post(return_job))
                .layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024)),
        );

        let worker_routes = Router::new().route("/heartbeat", post(heartbeat_worker));

        let api_v1_routes = Router::new()
            .nest("/context", context_routes)
            .nest("/jgraph", jgraph_routes)
            .nest("/queue", queue_routes)
            .nest("/attempt", attempt_routes)
            .nest("/worker", worker_routes);

        let app = Router::new()
            .route("/health", get(health))
            .nest("/api/v1", api_v1_routes)
            .merge(crate::ui::create_router())
            //.layer(axum::middleware::from_fn(http_metrics::track_metrics))
            .layer(TraceLayer::new_for_http())
            .with_state(self.app_state.clone());

        let listener = tokio::net::TcpListener::bind(self.app_state.config.listen_addr.clone())
            .await
            .with_context(|| {
                format!(
                    "Failed to bind TCP listener to address: {}",
                    self.app_state.config.listen_addr
                )
            })?;

        let shutdown_token = subsys.create_cancellation_token();

        info!(
            "🚀 Listening on {} at {}",
            self.app_state.config.listen_addr, self.app_state.config.base_url
        );

        // TODO: Timeouts
        // TODO: Compression
        // TODO: JWT
        axum::serve(listener, app)
            .with_graceful_shutdown(async move { shutdown_token.cancelled().await })
            .await?;

        info!("HttpApi subsystem stopped");

        Ok(())
    }
}
