use super::filters;
use crate::AppError;
use crate::repo::queue_control::{self, QueueControl};
use askama::Template;
use deadpool_postgres::GenericClient;

#[derive(Template)]
#[template(path = "admin/index.html")]
pub struct AdminView {
    pub top_nav: &'static str,
    pub queue: QueueControl,
}

/// The job queue switch and its explanation; swapped in place when the switch is flipped.
#[derive(Template)]
#[template(path = "admin/partials/queue.html")]
pub struct QueuePartial {
    pub queue: QueueControl,
}

/// Shown in the navigation bar of every page while the queue is disabled; empty otherwise.
#[derive(Template)]
#[template(path = "admin/partials/queue_badge.html")]
pub struct QueueBadgePartial {
    pub queue: QueueControl,
}

pub async fn index(db: &impl GenericClient) -> Result<AdminView, AppError> {
    Ok(AdminView {
        top_nav: "admin",
        queue: queue_control::get_queue_control(db).await?,
    })
}

pub async fn set_queue_enabled(
    db: &impl GenericClient,
    enabled: bool,
) -> Result<QueuePartial, AppError> {
    Ok(QueuePartial {
        queue: queue_control::set_queue_enabled(db, enabled).await?,
    })
}

pub async fn queue_badge(db: &impl GenericClient) -> Result<QueueBadgePartial, AppError> {
    Ok(QueueBadgePartial {
        queue: queue_control::get_queue_control(db).await?,
    })
}
