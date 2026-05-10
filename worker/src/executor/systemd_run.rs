use crate::executor::*;
use anyhow::{Context, Result, anyhow, bail, ensure};
use std::{os::unix::process::ExitStatusExt, path::Path, str::FromStr};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

pub struct SystemdRunExecutor {}

#[derive(Debug)]
pub struct SystemdRunOutput {
    pub result: JobOutcome,
    pub wall_time_ms: u64,
    pub cpu_time_ms: u64,
    pub memory_peak_bytes: u64,
    pub swap_peak_bytes: u64,
    pub stderr: String,
}

fn extract_systemd_run_output_from_stderr(stderr: String) -> Result<SystemdRunOutput> {
    // ❯ systemd-run --user --wait --same-dir --pipe --collect --property=Type=exec --property=RuntimeMaxSec=1 pwd
    // Running as unit: run-p119263-i119264.service
    // /home/richard
    // Finished with result: success
    // Main processes terminated with: code=exited, status=0/SUCCESS
    // Service runtime: 15ms
    // CPU time consumed: 2ms
    // Memory peak: 1.7M (swap: 0B)

    // Other forms of result and terminated lines are:
    //
    // Finished with result: exit-code
    // Main processes terminated with: code=exited, status=1/FAILURE
    //
    // Finished with result: timeout
    // Main processes terminated with: code=killed, status=15/TERM
    //
    // Finished with result: signal
    // Main processes terminated with: code=killed, status=9/KILL

    // First, split stderr into lines. We know a few things about the output:
    // - The first line will be "Running as unit: X", and we don't care about that
    // - The middle lines, if any, will be the application's stderr, we'll isolate this
    // - The last 5 lines hold valuable details we wish to extract
    let lines: Vec<&str> = stderr.lines().collect();

    // That means lines needs to have at least 6 lines to be useful. Anything less
    // and we don't know what to make of it.
    ensure!(
        lines.len() >= 6,
        "Unrecognized systemd-run output in stderr: {}",
        stderr
    );

    let len = lines.len();
    let footer_start_index = len - 5;

    // The user's stderr is everything between the first and the last 5 lines.
    let pure_stderr = if len > 6 {
        lines[1..footer_start_index].join("\n")
    } else {
        String::new()
    };

    let mut result = JobOutcome::Failure(FailureReason::Unknown("No result line found".into()));
    let mut exit_code: Option<i32> = None;
    let mut wall_time_ms: u64 = 0;
    let mut cpu_time_ms: u64 = 0;
    let mut memory_peak_bytes: u64 = 0;
    let mut swap_peak_bytes: u64 = 0;

    use byte_unit::Byte;
    use regex::Regex;

    //static RE_MEM: Lazy<Regex> =
    //Lazy::new(|| Regex::new(r"Memory peak: (.*?) \(swap: (.*?)\)").unwrap());
    let re_mem = Regex::new(r"Memory peak: (.*?) \(swap: (.*?)\)").unwrap();

    for line in &lines[footer_start_index..] {
        if let Some(value_str) = line.strip_prefix("Finished with result: ") {
            use FailureReason::*;
            use JobOutcome::*;
            result = match value_str {
                "success" => Success,
                "timeout" => Failure(RuntimeExceeded),
                "exit-code" => Failure(NonZeroExitCode(0)), // placeholder, filled below
                "signal" => Failure(Signal(0)),             // placeholder, filled below
                other => Failure(Unknown(format!("Unrecognized systemd result: '{other}'"))),
            };
        } else if let Some(value_str) = line.strip_prefix("Service runtime: ") {
            // TODO: Implement properly
            // let span: Span = value_str
            //     .trim()
            //     .parse()
            //     .context("Could not extract service runtime")?;
            // wall_time_ms = span.get_milliseconds() as u128;
        } else if let Some(value_str) = line.strip_prefix("CPU time consumed: ") {
            // TODO: Implement properly
            // let span: Span = value_str
            //     .trim()
            //     .parse()
            //     .context("Could not extract cpu time")?;
            // cpu_time_ms = span.get_milliseconds() as u128;
        } else if let Some(caps) = re_mem.captures(line) {
            memory_peak_bytes = Byte::from_str(caps.get(1).unwrap().as_str().trim())
                .context("Could not extract memory peak")?
                .as_u64();
            swap_peak_bytes = Byte::from_str(caps.get(2).unwrap().as_str().trim())
                .context("Could not extract swap peak")?
                .as_u64();
        }
    }

    Ok(SystemdRunOutput {
        result,
        wall_time_ms,
        cpu_time_ms,
        memory_peak_bytes,
        swap_peak_bytes,
        stderr: pure_stderr,
    })
}

// #[cfg(test)]
// mod tests {
//     use super::*;

//     #[test]
//     fn test_extract_systemd_run_output_from_stderr() -> anyhow::Result<()> {
//         {
//             let sample = r#"Running as unit: run-p119263-i119264.service
// /home/richard
// Finished with result: success
// Main processes terminated with: code=exited, status=0/SUCCESS
// Service runtime: 15ms
// CPU time consumed: 2ms
// Memory peak: 1.7M (swap: 0B)"#
//                 .to_string();

//             let result = extract_systemd_run_output_from_stderr(sample)?;
//             assert_eq!(result.stderr, "/home/richard");
//             assert!(result.result.is_none());
//             assert_eq!(result.memory_peak_bytes, 1_700_000);
//             assert_eq!(result.swap_peak_bytes, 0);
//             assert_eq!(result.wall_time_ms, 15);
//             assert_eq!(result.cpu_time_ms, 2);
//         }

//         {
//             let sample = r#"Running as unit: run-p119263-i119264.service
// /home/richard
// Finished with result: exit-code
// Main processes terminated with: code=exited, status=1/FAILURE
// Service runtime: 15ms
// CPU time consumed: 2ms
// Memory peak: 1.7M (swap: 0B)"#
//                 .to_string();

//             let result = extract_systemd_run_output_from_stderr(sample)?;
//             assert_eq!(result.stderr, "/home/richard");
//             assert_eq!(result.result, Some(FailureReason::NonzeroExitCode));
//         }

//         {
//             let sample = r#"Running as unit: run-p22402-i22702.service
// Finished with result: signal
// Main processes terminated with: code=killed, status=9/KILL
// Service runtime: 11.525s
// CPU time consumed: 2ms
// Memory peak: 1.9M (swap: 0B)"#
//                 .to_string();

//             let result = extract_systemd_run_output_from_stderr(sample)?;
//             assert_eq!(result.stderr, "");
//             assert_eq!(result.result, Some(FailureReason::Signal));
//         }

//         {
//             let sample = r#"Running as unit: run-p22402-i22702.service
// Finished with result: timeout
// Main processes terminated with: code=killed, status=15/TERM
// Service runtime: 11.525s
// CPU time consumed: 2ms
// Memory peak: 1.9M (swap: 0B)"#
//                 .to_string();

//             let result = extract_systemd_run_output_from_stderr(sample)?;
//             assert_eq!(result.stderr, "");
//             assert_eq!(result.result, Some(FailureReason::RuntimeExceeded));
//         }

//         Ok(())
//     }
// }

impl Executor for SystemdRunExecutor {
    async fn run(
        &self,
        job: &RunningJob,
        work_dir: &Path,
        cancel: CancellationToken,
    ) -> Result<ExecutionResult> {
        // https://www.freedesktop.org/software/systemd/man/latest/systemd-run.html
        // https://www.freedesktop.org/software/systemd/man/latest/systemd.resource-control.html
        let systemd_run_args: Vec<String> = vec![
            "--user".to_string(),
            "--wait".to_string(),
            "--same-dir".to_string(),
            "--pipe".to_string(),
            "--collect".to_string(),
            "--property=Type=exec".to_string(),
            format!("--property=RuntimeMaxSec={}", job.max_runtime_m * 60),
            // TODO: Use some %?
            format!("--property=MemoryHigh={}M", job.max_memory_mb - 200),
            format!("--property=MemoryMax={}M", job.max_memory_mb),
            // TODO: from job.vcpu
            format!("--property=CPUQuota={}%", 100 * 2),
        ];

        let user_command_args =
            shlex::split(&job.bin).ok_or_else(|| anyhow!("Could not split args: {}", job.bin))?;

        if user_command_args.is_empty() {
            bail!("Job command cannot be empty");
        }

        let bin = "systemd-run";
        let args = systemd_run_args.iter().chain(user_command_args.iter());

        let child = Command::new(bin)
            .args(args)
            .current_dir(work_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .process_group(0) // Make a separate process, not a child, to avoid signal propagation to it
            .spawn()
            .context("Could not spawn command")?;

        let child_res = tokio::select! {
            _ = cancel.cancelled() => {
                // NOTE: The child will be killed if this hits due to kill_on_drop
                tracing::info!("Canceled job");
                return Ok(ExecutionResult {
                    outcome: JobOutcome::Failure(FailureReason::Canceled),
                    stdout: "".to_string(),
                    stderr: "".to_string(),
                    max_mem_bytes_used: 0,
                    runtime_s: 0.0,
                });
            }
            res = child.wait_with_output() => {
                res.context("Could not wait on child")
            }
        };

        let output = child_res?;

        let systemd_run_output = extract_systemd_run_output_from_stderr(
            String::from_utf8_lossy(&output.stderr).to_string(),
        )
        .context("Could not extract systemd-run output from stderr")?;

        // Doesit say finished with result: timeout? Then make sure the reason is that.
        // Probably have to use humantime (already using it) jiff to parse 1min 76ms for runtime, CPU time.
        // And maybe humansize for the byte sizes.
        //
        // TODO: Probably add CPU time separate from wall time, swap usage.

        let outcome = if output.status.success() {
            if systemd_run_output.stderr.is_empty() {
                JobOutcome::Success
            } else {
                JobOutcome::Failure(FailureReason::NonEmptyStderr)
            }
        } else if let Some(code) = output.status.code() {
            JobOutcome::Failure(FailureReason::NonZeroExitCode(code))
        } else if let Some(signal) = output.status.signal() {
            JobOutcome::Failure(FailureReason::Signal(signal))
        } else {
            bail!("Unexpected: process must succeed, exit with code or signal");
        };

        Ok(ExecutionResult {
            outcome,
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: systemd_run_output.stderr,
            max_mem_bytes_used: 0, // TODO
            runtime_s: 0.0,        // TODO
        })
    }
}
