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
        let mut worker_txs = Vec::new();

        for _ in 0..self.writers {
            let (wtx, mut wrx) = mpsc::channel::<LogEntry>(32);
            let inner = self.inner.clone();
            worker_txs.push(wtx);
            tasks.spawn(async move {
                while let Some(entry) = wrx.recv().await {
                    if let Err(e) = inner.write(&entry).await {
                        tracing::error!("Failed to write log {}: {e}", entry.path);
                    }
                }
            });
        }

        // Dispatch loop: accept entries and round-robin them to workers
        let mut idx = 0;
        loop {
            tokio::select! {
                entry = rx.recv() => {
                    match entry {
                        Some(entry) => {
                            let _ = worker_txs[idx % self.writers].send(entry).await;
                            idx += 1;
                        }
                        None => break, // channel closed
                    }
                }
                _ = subsys.on_shutdown_requested() => {
                    break;
                }
            }
        }

        // Close the receiver to reject new sends
        rx.close();

        // Drain anything still buffered
        while let Some(entry) = rx.recv().await {
            let _ = worker_txs[idx % self.writers].send(entry).await;
            idx += 1;
        }

        // Drop worker senders so workers finish and exit
        drop(worker_txs);

        while let Some(result) = tasks.join_next().await {
            if let Err(e) = result {
                tracing::error!("Log writer task panicked: {e}");
            }
        }

        tracing::info!("Log store drained and shut down");

        Ok(())
    }
}
