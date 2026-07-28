use super::subsystem::*;
use super::*;
use crate::config;
use std::sync::Arc;
use tokio::sync::mpsc;

pub struct LogStoreSetup {
    pub handle: Arc<dyn LogStore>,
    pub subsystem: Option<Subsystem>,
}

pub async fn setup(config: &config::Config, aws_config: &aws_config::SdkConfig) -> LogStoreSetup {
    match &config.log_store {
        None => LogStoreSetup {
            handle: Arc::new(NullLogStore {}),
            subsystem: None,
        },
        Some(config::LogStore::File(base_path)) => {
            let capacity = 1000_usize;
            let (tx, rx) = mpsc::channel::<LogEntry>(capacity);
            LogStoreSetup {
                handle: Arc::new(LogStoreHandle {
                    tx,
                    path_builder: Arc::new(LocalPathBuilder {
                        base_path: base_path.into(),
                    }),
                    reader: Arc::new(reader::LocalReader {}),
                    capacity,
                }),
                subsystem: Some(Subsystem {
                    rx: Arc::new(tokio::sync::Mutex::new(rx)),
                    writers: 8,
                    inner: Arc::new(LocalWriter {}),
                }),
            }
        }
        Some(config::LogStore::S3 { bucket, prefix }) => {
            let client = aws_sdk_s3::Client::new(aws_config);
            let capacity = 10000_usize;
            let (tx, rx) = mpsc::channel::<LogEntry>(capacity);
            LogStoreSetup {
                handle: Arc::new(LogStoreHandle {
                    tx,
                    path_builder: Arc::new(S3PathBuilder {
                        bucket: bucket.clone(),
                        prefix: prefix.into(),
                    }),
                    reader: Arc::new(reader::S3Reader {
                        client: client.clone(),
                        bucket: bucket.clone(),
                    }),
                    capacity,
                }),
                subsystem: Some(Subsystem {
                    rx: Arc::new(tokio::sync::Mutex::new(rx)),
                    writers: 32,
                    inner: Arc::new(S3Writer {
                        client,
                        bucket: bucket.clone(),
                    }),
                }),
            }
        }
    }
}
