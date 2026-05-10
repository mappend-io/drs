use crate::{AppError, AppState, api, repo};
use askama::Template;
use uuid::Uuid;

#[derive(Template)]
#[template(path = "context/list.html")]
pub struct ContextListView {
    // TODO: Show number of successes, fails
    pub contexts: Vec<api::object::Context>,
}

pub async fn list(app_state: AppState) -> Result<ContextListView, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let contexts = repo::query::get_contexts(&tx).await?;
    Ok(ContextListView { contexts })
}

#[derive(Template)]
#[template(path = "context/detail.html")]
pub struct ContextDetailView {
    pub _context: api::object::Context,
}

pub async fn _detail(app_state: AppState, context_id: Uuid) -> Result<ContextDetailView, AppError> {
    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;
    let context = repo::query::get_context(&tx, context_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(ContextDetailView { _context: context })
}
