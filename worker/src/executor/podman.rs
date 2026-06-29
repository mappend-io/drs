use crate::executor::*;
use anyhow::{Context, Result, bail};
use chrono::Utc;
use dispatcherd::api;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;
use std::time::Duration;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

pub struct PodmanExecutor {
    pub extra_args: Vec<String>,
}

#[derive(Debug, Default)]
pub struct ParsedExecution {
    pub clean_stderr: String,
    pub cpu_usec: Option<u64>,
    pub cpu_user_usec: Option<u64>,
    pub cpu_sys_usec: Option<u64>,
    pub mem_peak_bytes: Option<u64>,
    pub io_rbytes: Option<u64>,
    pub io_wbytes: Option<u64>,
    pub exit_code: Option<i32>,
    pub termination_signal: Option<i32>,
}

pub fn parse_execution_output(raw_stderr: &str, status: ExitStatus) -> ParsedExecution {
    let mut parsed = ParsedExecution {
        exit_code: status.code(),
        termination_signal: status.signal(),
        ..Default::default()
    };

    if let Some(stats_idx) = raw_stderr.rfind("---STATS---") {
        parsed.clean_stderr = raw_stderr[..stats_idx].trim_end().to_string();
        let stats_block = &raw_stderr[stats_idx..];

        for line in stats_block.lines() {
            let line = line.trim();

            if let Some(val) = line.strip_prefix("MEM_PEAK=") {
                parsed.mem_peak_bytes = val.parse().ok();
            } else if let Some(val) = line.strip_prefix("CPU_USEC=") {
                parsed.cpu_usec = val.parse().ok();
            } else if let Some(val) = line.strip_prefix("CPU_USER_USEC=") {
                parsed.cpu_user_usec = val.parse().ok();
            } else if let Some(val) = line.strip_prefix("CPU_SYS_USEC=") {
                parsed.cpu_sys_usec = val.parse().ok();
            } else if let Some(val) = line.strip_prefix("IO_RBYTES=") {
                parsed.io_rbytes = val.parse().ok();
            } else if let Some(val) = line.strip_prefix("IO_WBYTES=") {
                parsed.io_wbytes = val.parse().ok();
            }
        }
    } else {
        parsed.clean_stderr = raw_stderr.to_string();
    }

    parsed
}

impl Executor for PodmanExecutor {
    async fn run(
        &self,
        job: &api::object::RunningJob,
        work_dir: &Path,
        cancel: CancellationToken,
    ) -> Result<ExecutionResult> {
        let work_dir_str = work_dir.to_str().context("Invalid work_dir path")?;

        let mut podman_args: Vec<String> = vec![
            "run".to_string(),
            "--rm".to_string(),
            format!("--volume={}:{}:rw", work_dir_str, work_dir_str),
            "--env=SPLIT_JGRAPH_NAME=jgraph_split.jgraph.json".to_string(),
        ];

        podman_args.extend(self.extra_args.clone());

        podman_args.extend(vec![
            format!("--workdir={}", work_dir_str),
            format!("--memory={}m", job.max_memory_mb),
            format!("--memory-reservation={}m", job.max_memory_mb),
            //format!("--cpus={}", 2.0), // TODO: Map this from job.vcpu
            "--entrypoint=sh".to_string(),
            job.image.clone(),
        ]);

        let wrapper_script = r#"
                    # Run the user's command
                    "$@";
                    ec=$?;

                    echo "---STATS---" >&2;
                    echo "MEM_PEAK=$(cat /sys/fs/cgroup/memory.peak 2>/dev/null)" >&2;

                    u="" us="" sy=""
                    while read -r key val rest; do
                        case "$key" in
                            usage_usec) u="$val" ;;
                            user_usec) us="$val" ;;
                            system_usec) sy="$val" ;;
                        esac
                    done < /sys/fs/cgroup/cpu.stat 2>/dev/null

                    if [ -n "$u" ]; then
                        echo "CPU_USEC=$u" >&2
                        echo "CPU_USER_USEC=$us" >&2
                        echo "CPU_SYS_USEC=$sy" >&2
                    fi

                    rb=0 wb=0
                    while read -r dev stats; do
                        # Split the stats string by spaces and loop over them
                        for kv in $stats; do
                            case "$kv" in
                                rbytes=*) rb=$((rb + ${kv#rbytes=})) ;;
                                wbytes=*) wb=$((wb + ${kv#wbytes=})) ;;
                            esac
                        done
                    done < /sys/fs/cgroup/io.stat 2>/dev/null

                    echo "IO_RBYTES=$rb" >&2
                    echo "IO_WBYTES=$wb" >&2

                    exit $ec
                "#;

        podman_args.push("-c".to_string());
        podman_args.push(wrapper_script.to_string());

        // The inner `sh -c` maps $0 to the first arg, and "$@" to the rest.
        // We pass "_" as $0, so the user's command correctly maps to "$@"
        podman_args.push("_".to_string());

        let user_command_args =
            shlex::split(&job.bin).with_context(|| format!("Could not split args: {}", job.bin))?;

        if user_command_args.is_empty() {
            bail!("Job command cannot be empty");
        }

        // Chain it all together
        let args = podman_args.iter().chain(user_command_args.iter());

        // Track the moment it starts
        let start = Utc::now();

        // 5. Spawn the command
        let child = Command::new("podman")
            .args(args)
            .current_dir(work_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true) // Triggers SIGKILL on the podman process if dropped
            .process_group(0) // Make a separate process, not a child, to avoid signal propagation to it
            .spawn()
            .context("Could not spawn podman command")?;

        let timeout_duration = Duration::from_secs(job.max_runtime_m as u64 * 60);

        // Select across Cancellation, Timeout, and Completion
        let child_res = tokio::select! {
            _ = cancel.cancelled() => {
                tracing::info!("Canceled job via token");
                return Ok(ExecutionResult {
                    outcome: api::input::JobReturnOutcome::Failure(api::object::FailureReason::Canceled),
                    stdout: String::new(),
                    stderr: String::new(),
                    max_mem_bytes_used: 0,
                    runtime_ms: 0,
                });
            }
            timeout_res = tokio::time::timeout(timeout_duration, child.wait_with_output()) => {
                match timeout_res {
                    Ok(wait_result) => wait_result.context("Could not wait on podman child"),
                    Err(_) => {
                        tracing::warn!("Job exceeded runtime limit. Terminating.");
                        return Ok(ExecutionResult {
                            outcome: api::input::JobReturnOutcome::Failure(api::object::FailureReason::RuntimeExceeded),
                            stdout: String::new(),
                            stderr: String::new(),
                            max_mem_bytes_used: 0, // Incomplete stats due to kill
                            runtime_ms: (job.max_runtime_m * 60 * 1000) as i64,
                        });
                    }
                }
            }
        };

        let runtime_ms = (Utc::now() - start).num_milliseconds();

        let output = child_res?;

        // Call the parse_execution_output() helper from our previous discussion here!
        let parsed_stats =
            parse_execution_output(&String::from_utf8_lossy(&output.stderr), output.status);

        // Evaluate outcome based on exit code or signal
        let outcome = if output.status.success() {
            api::input::JobReturnOutcome::Success
        } else if parsed_stats.exit_code == Some(137) || parsed_stats.termination_signal == Some(9)
        {
            // 137 is the standard exit code when a container is SIGKILL'd (often by OOM killer)
            api::input::JobReturnOutcome::Failure(api::object::FailureReason::MemoryExceeded)
        } else if let Some(ec) = parsed_stats.exit_code {
            api::input::JobReturnOutcome::Failure(api::object::FailureReason::NonZeroExitCode(ec))
        } else if let Some(signal) = parsed_stats.termination_signal {
            api::input::JobReturnOutcome::Failure(api::object::FailureReason::NonZeroExitCode(
                signal,
            ))
        } else {
            api::input::JobReturnOutcome::Failure(api::object::FailureReason::Unknown(
                String::from("Unknown output status"),
            ))
        };

        //println!("parsed stats: {:?}, job bin: {}", parsed_stats, job.bin);

        Ok(ExecutionResult {
            outcome,
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: parsed_stats.clean_stderr,
            max_mem_bytes_used: parsed_stats.mem_peak_bytes.unwrap_or(0) as i64,
            runtime_ms,
        })
    }
}

impl PodmanExecutor {
    pub async fn pull_image(image: &str) -> Result<()> {
        let args: Vec<String> = vec!["pull".to_string(), image.to_string()];
        let child = Command::new("podman")
            .args(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true) // Triggers SIGKILL on the podman process if dropped
            .process_group(0) // Make a separate process, not a child, to avoid signal propagation to it
            .spawn()
            .context("Could not spawn podman command to pull image")?;

        let res = child.wait_with_output().await?;
        if res.status.success() {
            Ok(())
        } else {
            bail!("Could not pull image: {}", image)
        }
    }
}
