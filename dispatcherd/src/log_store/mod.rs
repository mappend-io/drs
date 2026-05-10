use crate::AppError;
use anyhow::Result;
use async_trait::async_trait;
use bytes::Bytes;
use path_builder::*;
pub use setup::setup;
use std::sync::Arc;
use tokio::sync::mpsc;
use uuid::Uuid;
use writer::*;

mod path_builder;
mod reader;
mod setup;
mod subsystem;
mod writer;

// AppState holds onto this and sends bytes to store
#[async_trait]
pub trait LogStore: Send + Sync {
    async fn store(
        &self,
        jgraph_id: Uuid,
        job_id: Uuid,
        attempt_id: Uuid,
        stem: &str,
        bytes_zst: Bytes,
    ) -> Result<Option<String>, AppError>;

    async fn read_uncompressed(&self, path: &str) -> Result<String, AppError>;
}

// If we're not storing logs, use this dummy storage that does nothing
pub struct NullLogStore {}

#[async_trait]
impl LogStore for NullLogStore {
    async fn store(
        &self,
        _jgraph_id: Uuid,
        _job_id: Uuid,
        _attempt_id: Uuid,
        _stem: &str,
        _bytes_zst: Bytes,
    ) -> Result<Option<String>, AppError> {
        Ok(None)
    }

    async fn read_uncompressed(&self, _path: &str) -> Result<String, AppError> {
        Ok(String::new())
    }
}

// This handle sends entries to the logging channel
pub struct LogStoreHandle {
    tx: mpsc::Sender<LogEntry>,
    path_builder: Arc<dyn PathBuilder>,
    reader: Arc<dyn reader::LogReader>,
}

#[async_trait]
impl LogStore for LogStoreHandle {
    async fn store(
        &self,
        jgraph_id: Uuid,
        job_id: Uuid,
        attempt_id: Uuid,
        stem: &str,
        bytes_zst: Bytes,
    ) -> Result<Option<String>, AppError> {
        let path = self.path_builder.build(jgraph_id, job_id, attempt_id, stem);

        self.tx
            .send(LogEntry {
                path: path.clone(),
                data: bytes_zst,
            })
            .await
            .map_err(|_| AppError::Other("Log store channel closed".into()))?;

        Ok(Some(path))
    }

    async fn read_uncompressed(&self, path: &str) -> Result<String, AppError> {
        let compressed_bytes = self.reader.read(path).await?;

        use async_compression::tokio::bufread::ZstdDecoder;
        use tokio::io::AsyncReadExt;

        let mut reader = compressed_bytes.as_ref();
        let mut decoder = ZstdDecoder::new(&mut reader);
        let mut out = String::new();
        decoder
            .read_to_string(&mut out)
            .await
            .map_err(|e| AppError::Other(format!("Failed to decompress log {path}: {e}")))?;

        Ok(out)
    }
}
