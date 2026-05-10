use crate::{Config, log_store::LogStore};
use deadpool_postgres::Pool;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub db_pool: Pool,
    pub log_store: Arc<dyn LogStore>,
}
