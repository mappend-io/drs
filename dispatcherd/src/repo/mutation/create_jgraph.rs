use crate::api::object::{JgraphState, JobDependencyKind, JobState};
use crate::repo::DbExt;
use crate::{AppError, api};
use chrono::Utc;
use deadpool_postgres::GenericClient;
use uuid::Uuid;

pub async fn create_jgraphs(
    db: &impl GenericClient,
    jgraphs: &[api::object::Jgraph],
) -> Result<(), AppError> {
    let now = Utc::now();
    let ids: Vec<_> = jgraphs.iter().map(|j| j.id).collect();
    let context_ids: Vec<_> = jgraphs.iter().map(|j| j.context_id).collect();
    let labels: Vec<_> = jgraphs.iter().map(|j| j.label.clone()).collect();
    let priorities: Vec<_> = jgraphs.iter().map(|j| j.priority).collect();
    let default_images: Vec<_> = jgraphs.iter().map(|j| j.defaults.image.clone()).collect();
    let default_max_memory_mb: Vec<_> = jgraphs.iter().map(|j| j.defaults.max_memory_mb).collect();
    let default_max_runtime_m: Vec<_> = jgraphs.iter().map(|j| j.defaults.max_runtime_m).collect();
    let default_max_retries: Vec<_> = jgraphs.iter().map(|j| j.defaults.max_retries).collect();
    let default_max_job_reaps: Vec<_> = jgraphs.iter().map(|j| j.defaults.max_job_reaps).collect();

    db.execute_cached(
        "INSERT INTO jgraph
                (id, context_id, state, label, priority, default_image, default_max_memory_mb,
                default_max_runtime_m, default_max_retries, max_job_reaps, created_at)
                SELECT
                    id,
                    context_id,
                    $1,                 -- state
                    label,
                    priority,
                    default_image,
                    default_max_memory_mb,
                    default_max_runtime_m,
                    default_max_retries,
                    max_job_reaps,
                    $2                  -- created_at
                  FROM UNNEST(
                    $3::uuid[],         -- id
                    $4::uuid[],         -- context_id
                    $5::text[],         -- label
                    $6::bigint[],       -- priority
                    $7::text[],         -- default_image
                    $8::integer[],      -- default_max_memory_mb
                    $9::integer[],      -- default_max_runtime_m
                    $10::integer[],     -- default_max_retries
                    $11::integer[]      -- max_job_reaps
                  ) AS t(
                    id,
                    context_id,
                    label,
                    priority,
                    default_image,
                    default_max_memory_mb,
                    default_max_runtime_m,
                    default_max_retries,
                    max_job_reaps)",
        &[
            &JgraphState::Paused,
            &now,
            &ids,
            &context_ids,
            &labels,
            &priorities,
            &default_images,
            &default_max_memory_mb,
            &default_max_runtime_m,
            &default_max_retries,
            &default_max_job_reaps,
        ],
    )
    .await?;

    metrics::counter!("jgraphs_created_total").increment(jgraphs.len() as u64);

    Ok(())
}

#[derive(Debug)]
pub struct CreateJobInput {
    pub id: Uuid,
    pub jgraph_id: Uuid,
    pub parent_job_id: Option<Uuid>,
    pub ready: bool,
    pub uid: String,
    pub label: String,
    pub split: bool,
    pub bin: String,
    pub image: String,
    pub max_memory_mb: i32,
    pub max_runtime_m: i32,
    pub max_reaps: i32,
    pub max_retries: i32,
}

pub async fn create_jobs(db: &impl GenericClient, jobs: &[CreateJobInput]) -> Result<(), AppError> {
    let now = Utc::now();
    let jgraph_ids: Vec<_> = jobs.iter().map(|j| j.jgraph_id).collect();
    let ids: Vec<_> = jobs.iter().map(|j| j.id).collect();
    let parent_job_ids: Vec<_> = jobs.iter().map(|j| j.parent_job_id).collect();
    let states: Vec<_> = jobs
        .iter()
        .map(|j| {
            if j.ready {
                JobState::Ready
            } else {
                JobState::Blocked
            }
        })
        .collect();
    let uids: Vec<_> = jobs.iter().map(|j| j.uid.clone()).collect();
    let labels: Vec<_> = jobs.iter().map(|j| j.label.clone()).collect();
    let splits: Vec<_> = jobs.iter().map(|j| j.split).collect();
    let bins: Vec<_> = jobs.iter().map(|j| j.bin.clone()).collect();
    let images: Vec<_> = jobs.iter().map(|j| j.image.clone()).collect();
    let max_memory_mbs: Vec<_> = jobs.iter().map(|j| j.max_memory_mb).collect();
    let max_runtime_ms: Vec<_> = jobs.iter().map(|j| j.max_runtime_m).collect();
    let max_reaps: Vec<_> = jobs.iter().map(|j| j.max_reaps).collect();
    let max_retries: Vec<_> = jobs.iter().map(|j| j.max_retries).collect();

    db.execute_cached(
        "INSERT INTO job (
                    id,
                    jgraph_id,
                    parent_job_id,
                    state,
                    uid,
                    label,
                    split,
                    bin,
                    image,
                    max_memory_mb,
                    max_runtime_m,
                    next_max_memory_mb,
                    next_max_runtime_m,
                    max_reaps,
                    max_retries,
                    reaps_remaining,
                    retries_remaining,
                    created_at)
                SELECT
                    id,
                    jgraph_id,
                    parent_job_id,
                    state,
                    uid,
                    label,
                    split,
                    bin,
                    image,
                    max_memory_mb,
                    max_runtime_m,
                    max_memory_mb,
                    max_runtime_m,
                    max_reaps,
                    max_retries,
                    max_reaps,
                    max_retries,
                    $1                  -- created_at
                  FROM UNNEST(
                    $2::uuid[],         -- id
                    $3::uuid[],         -- jgraph_id
                    $4::uuid[],         -- parent_job_id
                    $5::job_state[],    -- state
                    $6::text[],         -- uid
                    $7::text[],         -- label
                    $8::boolean[],      -- split
                    $9::text[],         -- bin
                    $10::text[],         -- image
                    $11::int[],         -- max_memory_mb
                    $12::int[],         -- max_runtime_m
                    $13::int[],         -- max_reaps
                    $14::int[]          -- max_retries
                  ) AS t(
                    id,
                    jgraph_id,
                    parent_job_id,
                    state,
                    uid,
                    label,
                    split,
                    bin,
                    image,
                    max_memory_mb,
                    max_runtime_m,
                    max_reaps,
                    max_retries)",
        &[
            &now,
            &ids,
            &jgraph_ids,
            &parent_job_ids,
            &states,
            &uids,
            &labels,
            &splits,
            &bins,
            &images,
            &max_memory_mbs,
            &max_runtime_ms,
            &max_reaps,
            &max_retries,
        ],
    )
    .await?;

    metrics::counter!("jobs_created_total").increment(jobs.len() as u64);

    Ok(())
}

pub async fn create_job_dependencies(
    db: &impl GenericClient,
    deps: &[(Uuid, Uuid, JobDependencyKind)],
) -> Result<(), AppError> {
    let job_ids: Vec<_> = deps.iter().map(|(job_id, _, _)| job_id).collect();
    let dep_ids: Vec<_> = deps.iter().map(|(_, dep_id, _)| dep_id).collect();
    let kinds: Vec<_> = deps.iter().map(|(_, _, kind)| kind).collect();
    db.execute_cached(
        "INSERT INTO job_dependency
                (job_id, depends_on_job_id, kind)
                SELECT
                    job_id,
                    depends_on_job_id,
                    kind
                  FROM UNNEST(
                    $1::uuid[],                 -- job_id
                    $2::uuid[],                 -- depends_on_job_id
                    $3::job_dependency_kind[]   -- kind
                  ) AS t(
                    job_id,
                    depends_on_job_id,
                    kind)",
        &[&job_ids, &dep_ids, &kinds],
    )
    .await?;
    Ok(())
}
