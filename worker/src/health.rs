//! Tracks failed jobs in a row, to decide when this worker should pause before taking more work
//! and when it should stop because it can't run jobs at all.

use std::sync::Mutex;
use std::time::Duration;
use tokio::time::Instant;

/// The pause after a failed job, doubling with each failure in a row.
const FIRST_PAUSE: Duration = Duration::from_secs(5);
const MAX_PAUSE: Duration = Duration::from_mins(5);

/// Worker faults in a row before this worker decides it can't run jobs.
const MAX_WORKER_FAULTS: u32 = 3;

/// How a finished job went, as far as this worker's health is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Success,
    /// The job ran and failed. That says nothing about the worker, but a pause slows down a
    /// batch of failing jobs, and stops a fast-failing worker from taking more than its share.
    JobFailure,
    /// The job's code never ran (its image couldn't be pulled, or its container couldn't start).
    WorkerFault,
}

#[derive(Default)]
pub struct Health {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    failures_in_a_row: u32,
    worker_faults_in_a_row: u32,
    paused_until: Option<Instant>,
}

impl Health {
    /// Records a finished job, returning how long to pause before taking more work, if at all.
    pub fn record(&self, outcome: Outcome) -> Option<Duration> {
        let mut state = self.state.lock().unwrap();
        match outcome {
            Outcome::Success => {
                *state = State::default();
                return None;
            }
            // The job ran, so whatever was stopping jobs from running has cleared
            Outcome::JobFailure => state.worker_faults_in_a_row = 0,
            Outcome::WorkerFault => state.worker_faults_in_a_row += 1,
        }
        state.failures_in_a_row += 1;
        let pause = pause_after(state.failures_in_a_row);
        state.paused_until = Some(Instant::now() + pause);
        Some(pause)
    }

    /// Whether to hold off taking work because of recent failures.
    pub fn paused(&self) -> bool {
        let state = self.state.lock().unwrap();
        state
            .paused_until
            .is_some_and(|until| Instant::now() < until)
    }

    /// Whether this worker has had enough worker faults in a row that it should stop.
    pub fn cannot_run_jobs(&self) -> bool {
        self.worker_faults_in_a_row() >= MAX_WORKER_FAULTS
    }

    pub fn worker_faults_in_a_row(&self) -> u32 {
        self.state.lock().unwrap().worker_faults_in_a_row
    }
}

fn pause_after(failures_in_a_row: u32) -> Duration {
    // Capping the exponent keeps the multiplication from overflowing
    let doublings = failures_in_a_row.saturating_sub(1).min(16);
    FIRST_PAUSE.saturating_mul(1 << doublings).min(MAX_PAUSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_doubles_up_to_the_maximum() {
        let pauses: Vec<u64> = (1..=9).map(|n| pause_after(n).as_secs()).collect();
        assert_eq!(pauses, [5, 10, 20, 40, 80, 160, 300, 300, 300]);
        assert_eq!(pause_after(u32::MAX), MAX_PAUSE);
    }

    #[tokio::test]
    async fn success_clears_everything() {
        let health = Health::default();
        health.record(Outcome::WorkerFault);
        health.record(Outcome::JobFailure);
        assert!(health.paused());
        assert_eq!(health.record(Outcome::Success), None);
        assert!(!health.paused());
        assert_eq!(health.record(Outcome::JobFailure), Some(FIRST_PAUSE));
    }

    #[tokio::test]
    async fn only_worker_faults_in_a_row_stop_the_worker() {
        let health = Health::default();
        health.record(Outcome::WorkerFault);
        health.record(Outcome::WorkerFault);
        // A job that ran breaks the run of worker faults, but still counts towards the pause
        assert_eq!(
            health.record(Outcome::JobFailure),
            Some(Duration::from_secs(20))
        );
        health.record(Outcome::WorkerFault);
        health.record(Outcome::WorkerFault);
        assert!(!health.cannot_run_jobs());
        health.record(Outcome::WorkerFault);
        assert!(health.cannot_run_jobs());
    }

    #[tokio::test]
    async fn job_failures_never_stop_the_worker() {
        let health = Health::default();
        for _ in 0..100 {
            health.record(Outcome::JobFailure);
        }
        assert!(!health.cannot_run_jobs());
    }
}
