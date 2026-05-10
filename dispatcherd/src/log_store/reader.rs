use crate::AppError;
use async_trait::async_trait;
use aws_sdk_s3::primitives::ByteStream;
use bytes::Bytes;

#[async_trait]
pub trait LogReader: Send + Sync {
    async fn read(&self, path: &str) -> Result<Bytes, AppError>;
}

pub struct LocalReader;

#[async_trait]
impl LogReader for LocalReader {
    async fn read(&self, path: &str) -> Result<Bytes, AppError> {
        let file_path = path.strip_prefix("file://").unwrap_or(path);
        let data = tokio::fs::read(file_path)
            .await
            .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(Bytes::from(data))
    }
}

pub struct S3Reader {
    pub client: aws_sdk_s3::Client,
    pub bucket: String,
}

#[async_trait]
impl LogReader for S3Reader {
    async fn read(&self, path: &str) -> Result<Bytes, AppError> {
        let key = path
            .strip_prefix(&format!("s3://{}/", self.bucket))
            .unwrap_or(path);
        let res = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|e| AppError::Other(e.to_string()))?;

        let data = res
            .body
            .collect()
            .await
            .map_err(|e| AppError::Other(e.to_string()))?
            .into_bytes();

        Ok(data)
    }
}
