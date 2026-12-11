use crate::config::Config;
use crate::executor::{self, Executor, PodmanExecutor};
use crate::health::{self, Health};
use crate::resource::{ResourceLease, ResourcePool};
use crate::running_jobs::{JobRegistration, RunningJobs};
use anyhow::{Context, Result, bail};
use async_compression::tokio::bufread::{GzipDecoder, ZstdEncoder};
use chrono::Utc;
use dispatcherd::api;
use rand::RngExt;
use reqwest::multipart::{Form, Part};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, BufReader};
use tokio::time::{sleep, timeout};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::{debug, error, info, trace, warn};
use uuid::Uuid;

/// Why `Worker::run` returned.
#[derive(Debug, PartialEq, Eq)]
pub enum Stopped {
    /// It was asked to, by a signal or a spot interruption notice.
    Shutdown,
    /// It had too many worker faults in a row, so it stopped taking work and waited for its
    /// running jobs to finish.
    CannotRunJobs,
}

enum AfterFailures {
    TakeWork,
    Wait,
    Stop,
}

#[derive(Clone)]
pub struct Worker {
    config: Config,
    worker_id: Uuid,
    hostname: String,
    os_version: String,
    started_at: chrono::DateTime<chrono::Utc>,
    client: reqwest::Client,
    resources: Arc<Mutex<ResourcePool>>,
    job_completed_notify: Arc<tokio::sync::Notify>,
    image_pulls: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<bool>>>>>,
    running_jobs: RunningJobs,
    health: Arc<Health>,
}

impl Worker {
    pub async fn new(config: Config) -> Result<Self> {
        let client = reqwest::ClientBuilder::new()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        let resources = Arc::new(Mutex::new(ResourcePool::new(
            config.mem_mb_reservation,
            config.cpu_reservation,
        )?));

        let worker_id = config.worker_id.unwrap_or(Uuid::now_v7());
        let hostname = sysinfo::System::host_name().unwrap_or_else(|_| "unknown".into());
        let os_version = sysinfo::System::long_os_version().unwrap_or_else(|_| "unknown".into());

        Ok(Self {
            config,
            worker_id,
            hostname,
            os_version,
            started_at: chrono::Utc::now(),
            client,
            resources,
            job_completed_notify: Arc::new(tokio::sync::Notify::new()),
            image_pulls: Arc::new(Mutex::new(HashMap::new())),
            running_jobs: RunningJobs::new(),
            health: Arc::new(Health::default()),
        })
    }

    pub async fn heartbeat(
        &self,
        sys: &mut sysinfo::System,
    ) -> Result<api::output::WorkerHeartbeat> {
        sys.refresh_cpu_usage();
        sys.refresh_memory();

        // TODO: We'd need to know the disk to report space on (most importantly, / and wherever docker images go, probably)
        // Worker would need to be told this, we'll just report the worst of the disk usage.

        let url = format!("{}/api/v1/worker/heartbeat", self.config.dispatcherd_url);
        let req = api::input::WorkerHeartbeat {
            worker_id: self.worker_id,
            ephemeral: self.config.worker_id.is_none(),
            hostname: self.hostname.clone(),
            os_version: self.os_version.clone(),
            cpu_total: sys.cpus().len() as i64,
            memory_total_b: sys.total_memory() as i64,
            swap_total_b: sys.total_swap() as i64,
            cpu_used_pct: sys.global_cpu_usage() / 100.0,
            memory_used_b: sys.used_memory() as i64,
            swap_used_b: sys.used_swap() as i64,
            running_job_ids: self.running_jobs.ids(),
            started_at: self.started_at,
        };
        let res = self
            .client
            .post(url)
            .json(&req)
            .send()
            .await
            .context("Could not send worker heartbeat")?
            .error_for_status()
            .context("Heartbeat returned non-success status")?
            .json::<api::output::WorkerHeartbeat>()
            .await
            .context("Could not decode heartbeat response")?;
        Ok(res)
    }

    // TODO: Expose some nats subscriber to respond to a pub, or just
    // periodically publish, this worker's id, resource state, and maybe job
    // counts/metrics. An RPC could use that to collect data for all workers, or
    // show a live view of it in a cli, etc.

    pub async fn run(&self) -> Result<Stopped> {
        let mut stopped = Stopped::Shutdown;
        let mut poll_interval = self.config.initial_poll_interval;
        let tasks = TaskTracker::new();
        let shutdown_timeout = std::time::Duration::from_secs(60);
        let shutdown_token = CancellationToken::new();

        let mut next_cooldown_at = self.config.cooldown_interval.map(|interval| {
            tokio::time::Instant::now()
                + interval
                + Duration::from_secs(rand::rng().random_range(0..interval.as_secs()))
        });
        let mut cooling_down_since: Option<tokio::time::Instant> = None;

        // Periodic worker heartbeat
        {
            let heartbeat_interval = self.config.heartbeat_interval;
            let worker = self.clone();
            let shutdown_token = shutdown_token.clone();
            let mut sys = sysinfo::System::new().context("Could not read system information")?;

            // Initial refresh to populate baseline CPU stats
            sys.refresh_cpu_usage();
            sys.refresh_memory();

            tokio::spawn(async move {
                loop {
                    match worker.heartbeat(&mut sys).await {
                        Ok(res) => {
                            for id in res.canceled_running_job_ids {
                                if worker.running_jobs.cancel(&id) {
                                    // TODO: debug
                                    info!("Canceling running job {id}");
                                }
                            }
                        }
                        Err(e) => {
                            // TODO: debug
                            warn!("Heartbeat failed: {:#}", e);
                        }
                    }

                    tokio::select! {
                        biased;
                        _ = shutdown_token.cancelled() => break,
                        _ = sleep(heartbeat_interval) => {},
                    }
                }
            });
        }

        // Gracefully shutdown on signal
        {
            let token_clone = shutdown_token.clone();
            tokio::spawn(async move {
                use tokio::signal::unix::{SignalKind, signal};
                let mut sigterm =
                    signal(SignalKind::terminate()).expect("Failed to install SIGTERM handler");
                let mut sigint =
                    signal(SignalKind::interrupt()).expect("Failed to install SIGINT handler");

                tokio::select! {
                    _ = sigterm.recv() => {}
                    _ = sigint.recv() => {}
                }

                info!("Received shutdown signal...");
                token_clone.cancel();
            });
        }

        // Optionally gracefully shutdown when EC2 IMDS issues a Spot Interruption Notice
        if self.config.poll_imds_spot_interruption {
            tokio::spawn(imds_spot_interruption_poller(shutdown_token.clone()));
        }

        // Helper to apply an exponential backoff
        let backoff = |current: Duration| (current * 2).min(self.config.max_poll_interval);

        info!("Started, press CTRL+C to exit");

        // TODO: Add a config for how long we can be idle before we self-shutdown.

        // TODO: Make sure reqwest attempts retry for important things.

        loop {
            tokio::select! {
                biased;
                _ = shutdown_token.cancelled() => { break; }
                _ = sleep(poll_interval) => {}
                _ = self.job_completed_notify.notified() => poll_interval = self.config.initial_poll_interval
            }

            match self.after_failures(&mut stopped) {
                AfterFailures::TakeWork => {}
                AfterFailures::Wait => continue,
                AfterFailures::Stop => break,
            }

            // Cooldown periodically stops taking work so memory frees up to let large jobs through
            if let Some(cooldown_interval) = &self.config.cooldown_interval {
                if let Some(since) = cooling_down_since {
                    // We're in cooldown, check if all jobs completed or cooldown is over
                    if self.running_jobs.count() == 0
                        || since.elapsed() >= self.config.cooldown_duration
                    {
                        debug!("Cooldown ended after {:?}", since.elapsed());
                        cooling_down_since = None;
                        next_cooldown_at = Some(tokio::time::Instant::now() + *cooldown_interval);
                    } else {
                        // Still cooling down, skip taking
                        continue;
                    }
                } else if let Some(next_cooldown_at) = next_cooldown_at
                    && tokio::time::Instant::now() >= next_cooldown_at
                    && self.running_jobs.count() > 0
                {
                    debug!(
                        "Entering cooldown, {} jobs running",
                        self.running_jobs.count()
                    );
                    cooling_down_since = Some(tokio::time::Instant::now());
                    continue;
                }
            }

            // Briefly lock the resource pool and get a clone of the current state
            let resource_snapshot = {
                let resources = self.resources.lock().unwrap();
                resources.clone()
            };

            trace!("Resources: {:?}", resource_snapshot);

            if resource_snapshot.has_availability() {
                match self.take_job(&resource_snapshot).await {
                    Ok(Some(job)) => {
                        //info!("Took job: {:?}", job);

                        // We go back to quick polling once we know the queue is heating up
                        poll_interval = self.config.initial_poll_interval;

                        // Take a lease on the resources, will be returned when this is dropped.
                        // We do this before the spawn to avoid a race, but we must move it into
                        // the spawn so it's dropped when that task ends.
                        // TODO: Pass the job maybe, or at least pass vcpu when we add them
                        let lease =
                            ResourceLease::new(self.resources.clone(), 1, job.max_memory_mb);

                        let worker = self.clone();
                        tasks.spawn(async move {
                            // Move the lease inside the spawn to drop when it's finished
                            let _lease = lease;

                            let cancel = CancellationToken::new();
                            worker.running_jobs.insert(job.id, cancel.clone());

                            let _registration = JobRegistration {
                                registry: worker.running_jobs.clone(),
                                id: job.id,
                            };

                            // Move the lease into the task, it'll be dropped when the task completes
                            if let Err(e) = worker.execute_job(job, cancel).await {
                                warn!("Could not execute job: {:?}", e);
                            }

                            // Wake up the polling loop, odds are good new jobs are ready
                            worker.job_completed_notify.notify_one();
                        });
                    }
                    Ok(None) => {
                        // There was no work to do, backoff
                        poll_interval = backoff(poll_interval);
                    }
                    Err(e) => {
                        // Got an error when asking for work, backoff
                        debug!("Could not take job: {:?}", e);
                        poll_interval = backoff(poll_interval);
                    }
                }
            } else {
                // We are swamped, backoff
                poll_interval = backoff(poll_interval);
            }
        }

        self.running_jobs.cancel_all();

        if !tasks.is_empty() {
            info!("Waiting on outstanding jobs for {:?}...", shutdown_timeout);
        }

        tasks.close();

        match timeout(shutdown_timeout, tasks.wait()).await {
            Ok(_) => info!("All tasks completed."),
            Err(_) => warn!("Forced shutdown, timeout elapsed"),
        }

        info!("Service stopped.");

        Ok(stopped)
    }

    /// Whether recent failures should keep this worker from taking work. After a failed job it
    /// pauses. After enough worker faults in a row it takes no more work, and once its running
    /// jobs have finished it stops, so the machine can be replaced.
    fn after_failures(&self, stopped: &mut Stopped) -> AfterFailures {
        if self.health.cannot_run_jobs() {
            if *stopped != Stopped::CannotRunJobs {
                *stopped = Stopped::CannotRunJobs;
                error!(
                    "{} worker faults in a row, so this worker can't run jobs. Taking no more \
                     work, and stopping once its {} running jobs finish.",
                    self.health.worker_faults_in_a_row(),
                    self.running_jobs.count()
                );
            }
            if self.running_jobs.count() == 0 {
                return AfterFailures::Stop;
            }
            return AfterFailures::Wait;
        }
        if self.health.paused() {
            return AfterFailures::Wait;
        }
        AfterFailures::TakeWork
    }

    /// Notes how a job went, pausing before taking more work after a failure.
    fn note_outcome(&self, outcome: &api::input::JobReturnOutcome) {
        use api::input::JobReturnOutcome;
        let outcome = match outcome {
            JobReturnOutcome::Success => health::Outcome::Success,
            JobReturnOutcome::Failure(api::object::FailureReason::WorkerFault(_)) => {
                health::Outcome::WorkerFault
            }
            JobReturnOutcome::Failure(_) => health::Outcome::JobFailure,
        };
        if let Some(pause) = self.health.record(outcome) {
            if self.health.cannot_run_jobs() {
                // The run loop says it's stopping instead
            } else if outcome == health::Outcome::WorkerFault {
                warn!(
                    "Worker fault ({} in a row), pausing {pause:?} before taking more work",
                    self.health.worker_faults_in_a_row()
                );
            } else {
                info!("Job failed, pausing {pause:?} before taking more work");
            }
        }
    }

    /// Returns a job that failed before its code ran.
    async fn fail_before_running(
        &self,
        job_id: Uuid,
        started_at: chrono::DateTime<Utc>,
        reason: api::object::FailureReason,
    ) -> Result<()> {
        let metadata = api::input::JobReturn {
            id: job_id,
            outcome: api::input::JobReturnOutcome::Failure(reason),
            started_at,
            completed_at: Utc::now(),
            actual_memory_b: 0,
            actual_runtime_ms: 0,
        };
        self.note_outcome(&metadata.outcome);
        self.return_job(job_id, metadata, String::new(), String::new(), None)
            .await
    }

    // Try to take a job within the limits of a given resource snapshot
    async fn take_job(&self, res: &ResourcePool) -> Result<Option<api::object::RunningJob>> {
        let url = format!("{}/{}", self.config.dispatcherd_url, "api/v1/queue/take");
        let req = api::input::JobTake {
            max_memory_mb: res.available_mem_mb,
            worker_id: self.worker_id,
        };
        self.client
            .post(url)
            .json(&req)
            .send()
            .await?
            .json::<Option<api::object::RunningJob>>()
            .await
            .context("Could not take job")
    }

    async fn return_job(
        &self,
        token: Uuid,
        metadata: api::input::JobReturn,
        stdout: String,
        stderr: String,
        split_jgraph: Option<Vec<u8>>,
    ) -> Result<()> {
        let url = format!(
            "{}/{}/{}/return",
            self.config.dispatcherd_url, "api/v1/attempt", token
        );

        let mut form = Form::new().part(
            "metadata",
            Part::bytes(serde_json::to_vec(&metadata)?).mime_str("application/json")?,
        );

        if !stdout.is_empty() {
            let stdout = truncate_middle(&stdout, 32 * 1024); // 32KB at head, 32kb at tail, to be archived
            let stdout_compressed = compress_zstd(stdout.as_bytes()).await?;
            form = form.part(
                "stdout",
                Part::bytes(stdout_compressed).mime_str("application/zstd")?,
            );
        }

        if !stderr.is_empty()
            && matches!(metadata.outcome, api::input::JobReturnOutcome::Failure(_))
        {
            let stderr_tail = tail(&stderr, 4 * 1024); // 4KB tail of stderr for storage in db
            let stderr = truncate_middle(&stderr, 32 * 1024); // 32KB at head, 32kb at tail, to be archived
            let stderr_compressed = compress_zstd(stderr.as_bytes()).await?;

            form = form
                .part(
                    "stderr",
                    Part::bytes(stderr_compressed).mime_str("application/zstd")?,
                )
                .part("stderr_tail", Part::text(stderr_tail.to_string()));
        }

        if let Some(jgraph) = split_jgraph {
            form = form.part(
                "split_jgraph",
                Part::bytes(jgraph).mime_str("application/json")?,
            );
        }

        // TODO: This should retry on failure
        self.client
            .post(url)
            .multipart(form)
            .send()
            .await
            .context("Could not return job")?;

        Ok(())
    }

    async fn execute_job(
        &self,
        job: api::object::RunningJob,
        cancel: CancellationToken,
    ) -> Result<()> {
        let started_at = Utc::now();

        if false {
            let metadata = api::input::JobReturn {
                id: job.id,
                outcome: api::input::JobReturnOutcome::Success,
                started_at,
                completed_at: Utc::now(),
                actual_memory_b: 0,
                actual_runtime_ms: 0,
            };

            self.return_job(job.id, metadata, "".into(), "".into(), None)
                .await?;

            return Ok(());
        }

        // Ensure the podman image is pulled down, one at a time, parallel pulls
        // quickly use up all available space, even if it's the same image
        let image_pull_state = {
            let mut map = self.image_pulls.lock().unwrap();
            map.entry(job.image.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(false)))
                .clone()
        };

        {
            let mut pulled = image_pull_state.lock().await;
            if !*pulled {
                if let Err(e) = PodmanExecutor::pull_image(&job.image).await {
                    let error = format!("{e:#}");
                    // An image that doesn't exist fails on every worker, so it's the job's
                    // failure. Anything else (registry login, network, disk) is this worker's.
                    let reason = if executor::podman::is_missing_image(&error) {
                        api::object::FailureReason::Unknown(error)
                    } else {
                        api::object::FailureReason::WorkerFault(error)
                    };
                    return self.fail_before_running(job.id, started_at, reason).await;
                }
                *pulled = true;
            }
        }

        use tempfile::tempdir_in;
        // TODO: Take from config
        let work_dir = match tempdir_in("/dev/shm") {
            Ok(dir) => dir,
            Err(e) => {
                let reason = api::object::FailureReason::WorkerFault(format!(
                    "Could not create the job's work directory: {e:#}"
                ));
                return self.fail_before_running(job.id, started_at, reason).await;
            }
        };

        // - BTW: Don't waste time making temp folder/files for non-split job
        // - Let user specify temp dir. We'll make a 0700 dir within it for
        //   split_results.
        // - tempfile crate will use os-level stuff to clean things up if we
        //   screw up and don't remove it with drop
        // - on linux, we'll use /dev/shm/dispatcher/split_results or something.
        // - on mac/windows, use some system tempdir or accept an env/arg in
        //   config.
        // - This will keep the disk i/o out of the picture of split work, and
        //   we're already directly piping stdout/err to mem

        // TODO: Choose impl from config, dispatch somehow
        //let exec = executor::SystemdRunExecutor {};
        let exec = executor::PodmanExecutor {
            extra_args: self.config.podman_args.clone(),
        };
        let cancel_for_run = cancel.clone();
        let mut res = exec
            .run(&job, work_dir.path(), cancel_for_run)
            .await
            .unwrap_or_else(|err| executor::ExecutionResult {
                // Problems with the job itself come back as failures, so this is the worker's
                outcome: api::input::JobReturnOutcome::Failure(
                    api::object::FailureReason::WorkerFault(format!(
                        "Executor failed to run job: {err:#}"
                    )),
                ),
                stdout: String::new(),
                stderr: String::new(),
                max_mem_bytes_used: 0,
                runtime_ms: 0,
            });

        let mut split_jgraph: Option<Vec<u8>> = None;
        if job.split && matches!(res.outcome, api::input::JobReturnOutcome::Success) {
            match Self::read_split_jgraph_json(work_dir.path()).await {
                Ok(bytes) => {
                    split_jgraph = Some(bytes);
                }
                Err(e) => {
                    res.outcome =
                        api::input::JobReturnOutcome::Failure(api::object::FailureReason::Unknown(
                            format!("Could not read split jgraph: {:#}", e),
                        ));
                }
            }
        }

        let metadata = api::input::JobReturn {
            id: job.id,
            outcome: res.outcome,
            started_at,
            completed_at: Utc::now(),
            actual_memory_b: res.max_mem_bytes_used,
            actual_runtime_ms: res.runtime_ms,
        };

        if cancel.is_cancelled() {
            // We were canceled, don't return the job. We're probably shutting
            // down, maybe got a sigterm, don't treat that as the job's fault in
            // terms of retries.
            return Ok(());
        }

        self.note_outcome(&metadata.outcome);
        self.return_job(job.id, metadata, res.stdout, res.stderr, split_jgraph)
            .await?;

        Ok(())
    }

    async fn read_split_jgraph_json(work_dir: &Path) -> anyhow::Result<Vec<u8>> {
        let uncompressed_path = work_dir.join("jgraph_split.jgraph.json");
        if uncompressed_path.is_file() {
            return Ok(tokio::fs::read(&uncompressed_path).await?);
        }

        let compressed_path = work_dir.join("jgraph_split.jgraph.json.gz");
        if compressed_path.is_file() {
            let source = tokio::fs::File::open(&compressed_path).await?;
            let buffered = BufReader::new(source);
            let mut decoder = GzipDecoder::new(buffered);
            let mut out = Vec::new();
            decoder.read_to_end(&mut out).await?;
            return Ok(out);
        }

        bail!(
            "Neither 'jgraph_split.jgraph.json.gz' or 'jgraph_split.jgraph.json' found in work directory"
        )
    }
}

async fn imds_spot_interruption_poller(shutdown_token: CancellationToken) {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
        .expect("Failed to build IMDS client");

    let mut imds_token = String::new();

    loop {
        tokio::select! {
            biased;
            _ = shutdown_token.cancelled() => break,
            _ = sleep(std::time::Duration::from_secs(5)) => {}
        }

        // Ensure we have an IMDSv2 token
        if imds_token.is_empty()
            && let Ok(resp) = client
                .put("http://169.254.169.254/latest/api/token")
                .header("X-aws-ec2-metadata-token-ttl-seconds", "21600")
                .send()
                .await
            && resp.status().is_success()
            && let Ok(t) = resp.text().await
        {
            imds_token = t;
        }

        if imds_token.is_empty() {
            // Failed to get token, maybe IMDS is blocked or instance is starting, try again
            continue;
        }

        // Poll for termination notice: if this returns an OK, we're going down
        if let Ok(resp) = client
            .get("http://169.254.169.254/latest/meta-data/spot/instance-action")
            .header("X-aws-ec2-metadata-token", &imds_token)
            .send()
            .await
        {
            if resp.status() == reqwest::StatusCode::OK {
                warn!("EC2 Spot Interruption Notice received via IMDS, initiating shutdown");
                shutdown_token.cancel();
                break;
            } else if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
                // Token expired or invalid, clear it to re-fetch on next tick
                imds_token.clear();
            }
        }
    }
}

/// Keep up to `cap` bytes on either side of middle (or return the whole thing if
/// it's <= cap * 2)
pub fn truncate_middle(s: &str, cap: usize) -> String {
    if s.len() <= cap * 2 {
        return s.to_string();
    }

    // Find a newline near the head boundary to split cleanly
    let head_end = match s[..cap].rfind('\n') {
        Some(pos) => pos + 1, // include the newline
        None => cap,
    };

    // Find a newline near the tail boundary to split cleanly
    let tail_start = match s[s.len() - cap..].find('\n') {
        Some(pos) => s.len() - cap + pos + 1,
        None => s.len() - cap,
    };

    let skipped = tail_start - head_end;

    format!(
        "{}\n--- truncated {} bytes ---\n{}",
        &s[..head_end],
        skipped,
        &s[tail_start..],
    )
}

/// Extract the last `cap` bytes, splitting at a newline if possible
pub fn tail(s: &str, cap: usize) -> &str {
    if s.len() <= cap {
        return s;
    }

    let start = s.len() - cap;
    match s[start..].find('\n') {
        Some(pos) => &s[start + pos + 1..],
        None => &s[start..],
    }
}

async fn compress_zstd(input: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = ZstdEncoder::new(input);
    let mut compressed = Vec::new();
    encoder.read_to_end(&mut compressed).await?;
    Ok(compressed)
}
