use clap::Parser;
use humantime::parse_duration;
use uuid::Uuid;

#[derive(Clone, Debug, Parser)]
#[command(name = "worker")]
#[command(about = "Job worker")]
pub struct Config {
    /// dispatcherd server URL
    #[arg(long, env = "DISPATCHERD_URL", default_value = "http://localhost:3000")]
    pub dispatcherd_url: String,

    /// Log level
    #[arg(long, env = "RUST_LOG", default_value = concat!(env!("CARGO_PKG_NAME"), "=info"))]
    pub log_level: String,

    /// Use pretty logging instead of JSON
    #[arg(long, env = "PRETTY_LOG")]
    pub pretty_log: bool,

    /// Leave empty to generate an ID dynamically for ephemeral workers
    #[arg(long, env = "WORKER_ID")]
    pub worker_id: Option<Uuid>,

    /// Memory MB to reserve for host, we'll use the rest
    #[arg(long, env = "MEM_MB_RESERVATION", default_value = "2048")]
    pub mem_mb_reservation: i32,

    /// CPUs to reserve for the host, we'll use the rest
    #[arg(long, env = "CPU_RESERVATION", default_value = "1")]
    pub cpu_reservation: i32,

    #[arg(long, env = "HEARTBEAT_INTERVAL", default_value = "60s", value_parser = parse_duration)]
    pub heartbeat_interval: std::time::Duration,

    #[arg(long, env = "MAX_POLL_INTERVAL", default_value = "5s", value_parser = parse_duration)]
    pub max_poll_interval: std::time::Duration,

    #[arg(long, env = "INITIAL_POLL_INTERVAL", default_value = "100ms", value_parser = parse_duration)]
    pub initial_poll_interval: std::time::Duration,

    /// Extra arguments to pass to podman run (e.g. --volume=/assets:/assets or --volume=/scratch:/scratch:rw)
    #[arg(long, env = "PODMAN_ARGS", value_delimiter = ',')]
    pub podman_args: Vec<String>,

    /// Poll IMDS for EC2 Spot Interruption notices and shut down gracefully
    #[arg(long, env = "POLL_IMDS_SPOT_INTERRUPTION")]
    pub poll_imds_spot_interruption: bool,

    #[arg(long, env = "COOLDOWN_INTERVAL", value_parser = parse_duration)]
    pub cooldown_interval: Option<std::time::Duration>,

    #[arg(long, env = "COOLDOWN_DURATION", default_value = "5m", value_parser = parse_duration)]
    pub cooldown_duration: std::time::Duration,
}

impl Config {
    pub fn load() -> Config {
        Config::parse()
    }
}
