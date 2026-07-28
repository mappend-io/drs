pub use app_state::AppState;
pub use config::Config;
pub use error::AppError;

use anyhow::{Context, Result};
use tokio_graceful_shutdown::{IntoSubsystem, SubsystemBuilder, SubsystemHandle, Toplevel};

pub mod api;
pub mod app_state;
pub mod config;
pub mod error;
pub mod handlers;
pub mod http_subsystem;
pub mod log_store;
pub mod logging;
pub mod maintenance;
pub mod metrics;
pub mod repo;
pub mod ui;
pub mod utils;

pub fn create_pool(database_url: &str, max_connections: i32) -> Result<deadpool_postgres::Pool> {
    use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
    use tokio_postgres::NoTls;
    use tokio_postgres::config::SslMode;

    let pg_config: tokio_postgres::Config = database_url.parse().context("Invalid database URL")?;

    let mgr_config = ManagerConfig {
        recycling_method: RecyclingMethod::Fast,
    };

    let requires_tls = match pg_config.get_ssl_mode() {
        SslMode::Disable => false,
        // If the URL specifies ?sslmode=require or ?sslmode=prefer (which is the default if omitted)
        SslMode::Require | SslMode::Prefer => true,
        _ => true,
    };

    let mgr = if requires_tls {
        use rustls::ClientConfig;
        use tokio_postgres_rustls::MakeRustlsConnect;

        let mut root_store = rustls::RootCertStore::empty();
        for cert in rustls_native_certs::load_native_certs().expect("Could not load native certs") {
            let _ = root_store.add(cert);
        }

        let config = ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth();

        let tls = MakeRustlsConnect::new(config);

        Manager::from_config(pg_config, tls, mgr_config)
    } else {
        Manager::from_config(pg_config, NoTls, mgr_config)
    };

    Pool::builder(mgr)
        .max_size(max_connections as usize)
        .build()
        .context("Could not create pool")
}

mod embedded {
    use refinery::embed_migrations;
    embed_migrations!("./migrations");
}

pub async fn run_migrations(db_pool: deadpool_postgres::Pool) -> Result<()> {
    let mut db = db_pool.get().await?;
    let report = embedded::migrations::runner().run_async(&mut **db).await?;
    tracing::info!(
        "Applied {} db migrations",
        report.applied_migrations().len()
    );
    Ok(())
}

pub async fn start_dispatcherd() -> Result<()> {
    // Slurp from .env
    dotenvy::dotenv().ok();

    // Load config
    let config = Config::load();

    // Setup logging
    logging::setup_logging(&config.log_level, config.pretty_log);

    // Setup telemetry
    metrics::init_telemetry()?;

    // Setup db
    let db_pool = create_pool(&config.database_url, config.database_connections_max)?;

    // Run migrations
    run_migrations(db_pool.clone()).await?;

    // Use an adaptive retry config with high max attempts to allow S3
    // enough time to repartition and handle rate-limiting gracefully
    let retry_config = aws_config::retry::RetryConfig::adaptive()
        .with_max_attempts(60)
        .with_initial_backoff(std::time::Duration::from_millis(200))
        .with_max_backoff(std::time::Duration::from_secs(120));

    // Setup aws client, in case we need it
    let aws_config = aws_config::defaults(aws_config::BehaviorVersion::latest())
        .retry_config(retry_config)
        .load()
        .await;

    // Setup log store
    let log_store_setup = log_store::setup(&config, &aws_config).await;

    // Initialize app state
    let app_state = AppState {
        db_pool,
        config,
        log_store: log_store_setup.handle,
    };

    let http_api_subsys = http_subsystem::Subsystem {
        app_state: app_state.clone(),
    };

    let maint_subsys = maintenance::Subsystem {
        app_state: app_state.clone(),
    };

    let metrics_subsys = metrics::Subsystem {
        app_state: app_state.clone(),
    };

    tracing::info!("Starting dispatcherd, press C-c to stop...");

    Toplevel::new(async |top: &mut SubsystemHandle| {
        if let Some(subsys) = log_store_setup.subsystem {
            top.start(SubsystemBuilder::new("LogStore", subsys.into_subsystem()));
        }

        top.start(SubsystemBuilder::new(
            "Metrics",
            metrics_subsys.into_subsystem(),
        ));

        top.start(SubsystemBuilder::new(
            "Maintenance",
            maint_subsys.into_subsystem(),
        ));

        top.start(SubsystemBuilder::new(
            "HttpApi",
            http_api_subsys.into_subsystem(),
        ));
    })
    .catch_signals()
    .handle_shutdown_requests(std::time::Duration::from_secs(30))
    .await
    .map_err(Into::into)
}
