use crate::AppError;
use async_trait::async_trait;
use aws_sdk_s3::primitives::ByteStream;
use bytes::Bytes;

pub struct LogEntry {
    pub path: String,
    pub data: Bytes,
}

#[async_trait]
pub trait LogWriter: Send + Sync {
    async fn write(&self, entry: &LogEntry) -> Result<(), AppError>;
}

pub struct LocalWriter;

#[async_trait]
impl LogWriter for LocalWriter {
    async fn write(&self, entry: &LogEntry) -> Result<(), AppError> {
        if let Some(parent) = std::path::Path::new(&entry.path).parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| AppError::Other(e.to_string()))?;
        }
        tokio::fs::write(&entry.path, &entry.data)
            .await
            .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(())
    }
}

pub struct S3Writer {
    pub client: aws_sdk_s3::Client,
    pub bucket: String,
}

#[async_trait]
impl LogWriter for S3Writer {
    async fn write(&self, entry: &LogEntry) -> Result<(), AppError> {
        let key = entry
            .path
            .strip_prefix(&format!("s3://{}/", self.bucket))
            .unwrap_or(&entry.path);
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .content_type("application/zstd")
            .body(ByteStream::from(entry.data.clone()))
            .send()
            .await
            .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(())
    }
}
