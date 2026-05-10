use clap::Parser;
use humantime::parse_duration;

#[derive(Clone, Debug, Parser)]
#[command(name = "dispatcherd")]
#[command(about = "Job dispatcher")]
pub struct Config {
    /// Log level
    #[arg(long, env = "RUST_LOG", default_value = concat!(env!("CARGO_PKG_NAME"), "=info"))]
    pub log_level: String,

    /// Use pretty logging instead of JSON
    #[arg(long, env = "PRETTY_LOG")]
    pub pretty_log: bool,

    /// Listen address
    #[arg(long, env = "LISTEN_ADDR", default_value = "0.0.0.0:3000")]
    pub listen_addr: String,

    /// Base URL
    #[arg(long, env = "BASE_URL", default_value = "http://localhost:3000")]
    pub base_url: String,

    /// Database filename
    #[arg(long, env = "DATABASE_URL")]
    pub database_url: String,

    /// Max database connections
    #[arg(long, env = "DATABASE_CONNECTIONS_MAX", default_value = "10")]
    pub database_connections_max: i32,

    /// Log store destination (eg /path/to/logs, file:///path/to/logs, s3://my-bucket/prefix).
    #[arg(long, env = "LOG_STORE")]
    pub log_store: Option<LogStore>,

    #[arg(long, env = "MAINTENANCE_INTERVAL", default_value = "1m", value_parser = parse_duration)]
    pub maintenance_interval: std::time::Duration,

    #[arg(long, env = "IDEMPOTENCY_EXPIRATION", default_value = "1h", value_parser = parse_duration)]
    pub idempotency_expiration: std::time::Duration,

    #[arg(long, env = "ORPHAN_JOB_EXPIRATION", default_value = "2m", value_parser = parse_duration)]
    pub orphan_job_expiration: std::time::Duration,

    #[arg(long, env = "JGRAPH_EXPIRATION", default_value = "2w", value_parser = parse_duration)]
    pub jgraph_expiration: std::time::Duration,
}

impl Config {
    pub fn load() -> Config {
        Config::parse()
    }
}

#[derive(Clone, Debug)]
pub enum LogStore {
    File(std::path::PathBuf),
    S3 { bucket: String, prefix: String },
}

impl std::str::FromStr for LogStore {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err("Log store path cannot be empty".to_string());
        }

        if let Some(s3_uri) = s.strip_prefix("s3://") {
            let (bucket, prefix) = match s3_uri.split_once('/') {
                Some((b, p)) => (b, p),
                None => (s3_uri, ""),
            };

            if bucket.is_empty() {
                return Err("S3 URI must contain a bucket name".to_string());
            }

            Ok(LogStore::S3 {
                bucket: bucket.to_string(),
                prefix: prefix.to_string(),
            })
        } else if let Some(path) = s.strip_prefix("file://") {
            Ok(LogStore::File(std::path::PathBuf::from(path)))
        } else {
            // Treat as a local file path if no scheme
            Ok(LogStore::File(std::path::PathBuf::from(s)))
        }
    }
}
