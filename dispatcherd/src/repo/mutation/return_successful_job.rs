use crate::AppError;
use crate::api;
use crate::api::object::{JgraphState, JobDependencyKind, JobState};
use crate::repo::DbExt;
use chrono::Utc;
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub struct SplitJobs {
    pub jobs: Vec<super::CreateJobInput>,
    pub deps: Vec<(Uuid, Uuid, JobDependencyKind)>,
}

pub async fn return_successful_job(
    db: &impl GenericClient,
    running_job_id: Uuid,
    input: &api::input::JobReturn,
    split_jobs: Option<SplitJobs>,
    stdout_zst_path: &Option<String>,
) -> Result<(), AppError> {
    // Roughly speaking:
    // - Remove the running_job
    // - Update the job_state
    // - Graft in the split jobs, if it was a split job (add jobs, deps)
    // - Unblock any successors, if they no longer have any unmet deps (counter? select?) and set their state from Blocked to Ready
    // - Get jgraph state:
    //   - If it's pausing, failing, don't add new jobs to ready_job (although after jobs should probably be added?)
    //   - If it's running, add newly unblocked jobs to ready_job
    //   - If it's running, if we have on succesors, see if we should complete the jgraph
    //   - If it's pausing, see if this was the last running job for the graph, if so, move to paused
    //   - If it's failing, see if this was the last running job, if so move it to failed (hmm, although we want to make sure the after jobs run..?)

    let now = Utc::now();

    // Find the running job and it's details
    let (job_id, jgraph_id, is_split, jgraph_state, jgraph_priority, worker_id, max_memory_mb, max_runtime_m) = db
        .query_opt_cached(
            "SELECT r.job_id, r.jgraph_id, j.split, g.state, g.priority, r.worker_id, r.max_memory_mb, r.max_runtime_m
               FROM running_job r
               JOIN job j ON j.id = r.job_id
               JOIN jgraph g ON g.id = r.jgraph_id
              WHERE r.id = $1
                FOR UPDATE OF g",
            &[&running_job_id],
        )
        .await?
        .map(|row| -> Result<_, AppError> {
            Ok((
                row.try_get::<_, Uuid>(0)?,
                row.try_get::<_, Uuid>(1)?,
                row.try_get::<_, bool>(2)?,
                row.try_get::<_, JgraphState>(3)?,
                row.try_get::<_, i64>(4)?,
                row.try_get::<_, Uuid>(5)?,
                row.try_get::<_, i32>(6)?,
                row.try_get::<_, i32>(7)?,
            ))
        })
        .transpose()?
        .ok_or(AppError::NotFound)?;

    // The job is no longer running, remove it from running_job
    db.execute_cached("DELETE FROM running_job WHERE id = $1", &[&running_job_id])
        .await?;

    // This is the success path, mark the job as succeeded
    db.execute_cached(
        "UPDATE job
            SET state = $1,
                completed_at = $2,
                last_runtime_ms = $3
          WHERE id = $4",
        &[
            &JobState::Succeeded,
            &input.completed_at,
            &input.actual_runtime_ms,
            &job_id,
        ],
    )
    .await?;

    // Add a job_attempt
    db.execute_cached(
        "INSERT INTO job_attempt
                (id, job_id, jgraph_id, worker_id, max_memory_mb, max_runtime_m, started_at, completed_at, success, runtime_ms, memory_peak_bytes, stdout_zst_path)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        &[
            &running_job_id,
            &job_id,
            &jgraph_id,
            &worker_id,
            &max_memory_mb,
            &max_runtime_m,
            &input.started_at,
            &input.completed_at,
            &true,
            &input.actual_runtime_ms,
            &input.actual_memory_b,
            &stdout_zst_path,
        ],
    )
    .await?;

    db.execute_cached(
        "UPDATE job
            SET state = $1,
                completed_at = $2,
                last_runtime_ms = $3
          WHERE id = $4",
        &[
            &JobState::Succeeded,
            &input.completed_at,
            &input.actual_runtime_ms,
            &job_id,
        ],
    )
    .await?;

    // If this was a split job, graft the result
    if is_split && let Some(subgraph) = &split_jobs {
        graft_subgraph(db, job_id, subgraph).await?;
    } else if is_split && split_jobs.is_none() {
        return Err(AppError::Other("Split job did not return a jgraph".into()));
    }

    // Unblock successors who have fully satisfied dependencies
    let unblocked = db
        .execute_cached(
            "UPDATE job
            SET state = $1
          WHERE jgraph_id = $3
            AND state = $2
            AND id IN (
                SELECT job_id FROM job_dependency
                 WHERE depends_on_job_id = $4
            )
            AND NOT EXISTS (
                SELECT 1 FROM job_dependency d
                  JOIN job dep ON dep.id = d.depends_on_job_id
                 WHERE d.job_id = job.id
                   AND (
                       (d.kind = $5 AND dep.state != $7)
                    OR (d.kind = $6 AND dep.state NOT IN ($7, $8))
                   )
            )",
            &[
                &JobState::Ready,
                &JobState::Blocked,
                &jgraph_id,
                &job_id,
                &JobDependencyKind::AfterOk,
                &JobDependencyKind::After,
                &JobState::Succeeded,
                &JobState::Failed,
            ],
        )
        .await?;

    tracing::trace!("Unblocked {unblocked} successors");

    // If the graph is running, enqueue newly unblocked jobs
    // TODO: Careful that we'll also enqueue "after" jobs if they are no unblocked, even if we're Failing
    if matches!(jgraph_state, JgraphState::Running) {
        let num = db.execute_cached(
            "INSERT INTO ready_job
                    (job_id, jgraph_id, priority, queued_at, image, bin, split, max_memory_mb, max_runtime_m)
             SELECT  j.id, $1, $2, $3, j.image, j.bin, j.split, j.next_max_memory_mb, j.next_max_runtime_m
               FROM job j
              WHERE j.jgraph_id = $1
                AND j.state = $4
                AND NOT EXISTS (SELECT 1 FROM ready_job r WHERE r.job_id = j.id)",
                &[

                    &jgraph_id,
                    &jgraph_priority,
                    &now,
                    &JobState::Ready,
                ]).await?;
        tracing::trace!("Added {num} ready jobs");
    }

    super::settle_jgraph_state(db, jgraph_id, &now).await?;

    metrics::counter!("jobs_succeeded_total").increment(1);
    metrics::histogram!("job_success_duration_seconds")
        .record(std::time::Duration::from_millis(input.actual_runtime_ms as u64).as_secs_f64());

    Ok(())
}

async fn graft_subgraph(
    db: &impl GenericClient,
    split_job_id: Uuid,
    subgraph: &SplitJobs,
) -> Result<(), AppError> {
    // An empty split result is as if no split happened, nothing to graft
    if subgraph.jobs.is_empty() {
        return Ok(());
    }

    // TODO: add parent_job_id to job, will we ever use it? Maybe for a ui, or checks on uniqueness of label/uid?
    // Although we could do those uniqueness checks in the handler as a validation on the jgraph.

    // Collect the successors of the split job, we'll need this shortly
    let successors: Vec<(Uuid, JobDependencyKind)> = db
        .query_cached(
            "SELECT job_id, kind FROM job_dependency WHERE depends_on_job_id = $1",
            &[&split_job_id],
        )
        .await?
        .into_iter()
        .map(|row| -> Result<_, AppError> {
            Ok((
                row.try_get::<_, Uuid>(0)?,
                row.try_get::<_, JobDependencyKind>(1)?,
            ))
        })
        .collect::<Result<_, _>>()?;

    // Add the new jobs as blocked (they will be unblocked in the normal sweep post-graft)
    super::create_jobs(db, &subgraph.jobs).await?;

    // Add the dependencies within the split graph
    super::create_job_dependencies(db, &subgraph.deps).await?;

    // Build up the initial and terminal jobs of the subgraph
    let subgraph_ids: Vec<Uuid> = subgraph.jobs.iter().map(|j| j.id).collect();
    let dep_sources: std::collections::HashSet<Uuid> =
        subgraph.deps.iter().map(|(job_id, _, _)| *job_id).collect();
    let dep_targets: std::collections::HashSet<Uuid> =
        subgraph.deps.iter().map(|(_, dep_id, _)| *dep_id).collect();

    // Initial: these jobs don't depend on anything
    let initial_jobs: Vec<Uuid> = subgraph_ids
        .iter()
        .filter(|id| !dep_sources.contains(id))
        .copied()
        .collect();

    // Terminal: nothing depends on this job
    let terminal_jobs: Vec<Uuid> = subgraph_ids
        .iter()
        .filter(|id| !dep_targets.contains(id))
        .copied()
        .collect();

    // Discard the dependencies on the split job, those are now depending on the
    // terminal jobs of the subgraph
    db.execute_cached(
        "DELETE FROM job_dependency WHERE depends_on_job_id = $1",
        &[&split_job_id],
    )
    .await?;

    // Collect all new dependencies and add them in bulk
    let mut deps = vec![];

    // Add dependencies on the split job for each initial job
    for initial_job_id in &initial_jobs {
        deps.push((*initial_job_id, split_job_id, JobDependencyKind::AfterOk));
    }

    // Similar, but for each terminal job, those should be added as dependencies
    // of the split job's original successors
    for terminal_id in &terminal_jobs {
        for (successor_id, kind) in &successors {
            deps.push((*successor_id, *terminal_id, *kind));
        }
    }

    super::create_job_dependencies(db, &deps).await?;

    Ok(())
}
