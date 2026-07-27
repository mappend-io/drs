use super::*;
use anyhow::Result;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_graceful_shutdown::{IntoSubsystem, SubsystemHandle};

pub struct Subsystem {
    pub rx: Arc<tokio::sync::Mutex<mpsc::Receiver<LogEntry>>>,
    pub writers: usize,
    pub inner: Arc<dyn LogWriter>,
}

impl IntoSubsystem<anyhow::Error> for Subsystem {
    async fn run(self, subsys: &mut SubsystemHandle) -> Result<()> {
        let mut rx = Arc::try_unwrap(self.rx)
            .expect("Subsystem should have sole ownership of rx")
            .into_inner();

        let mut tasks = tokio::task::JoinSet::new();
        let semaphore = Arc::new(tokio::sync::Semaphore::new(self.writers));
        let mut permit: Option<tokio::sync::OwnedSemaphorePermit> = None;

        loop {
            tokio::select! {
                Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                    if let Err(e) = result {
                        tracing::error!("Log writer task panicked: {e}");
                    }
                }
                _ = subsys.on_shutdown_requested() => {
                    break;
                }
                Ok(p) = semaphore.clone().acquire_owned(), if permit.is_none() => {
                    permit = Some(p);
                }
                entry = rx.recv(), if permit.is_some() => {
                    match entry {
                        Some(entry) => {
                            let p = permit.take().unwrap();
                            let inner = self.inner.clone();
                            tasks.spawn(async move {
                                let _permit = p;
                                if let Err(e) = inner.write(&entry).await {
                                    tracing::error!("Failed to write log {}: {e}", entry.path);
                                }
                            });
                        }
                        None => break, // channel closed
                    }
                }
            }
        }

        // Close the receiver to reject new sends
        rx.close();

        // Drain anything still buffered in the channel
        loop {
            tokio::select! {
                Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                    if let Err(e) = result {
                        tracing::error!("Log writer task panicked: {e}");
                    }
                }
                Ok(p) = semaphore.clone().acquire_owned(), if permit.is_none() => {
                    permit = Some(p);
                }
                entry = rx.recv(), if permit.is_some() => {
                    match entry {
                        Some(entry) => {
                            let p = permit.take().unwrap();
                            let inner = self.inner.clone();
                            tasks.spawn(async move {
                                let _permit = p;
                                if let Err(e) = inner.write(&entry).await {
                                    tracing::error!("Failed to write log {}: {e}", entry.path);
                                }
                            });
                        }
                        None => break, // drain complete
                    }
                }
            }
        }

        // Await any pending tasks that are still uploading to S3
        while let Some(result) = tasks.join_next().await {
            if let Err(e) = result {
                tracing::error!("Log writer task panicked: {e}");
            }
        }

        tracing::info!("Log store drained and shut down");

        Ok(())
    }
}
