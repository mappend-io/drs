use crate::repo::idempotency;
use crate::{AppError, api};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

// TODO: I'm not so sure this is so necessary. It at least needs to be async for
// meaty requests.
pub fn hash_request<T: std::hash::Hash>(req: &T) -> Vec<u8> {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    req.hash(&mut hasher);
    hasher.finish().to_be_bytes().to_vec()
}

pub fn idempotency_outcome_to_response(
    outcome: idempotency::IdempotencyResult,
) -> axum::response::Response {
    match outcome {
        idempotency::IdempotencyResult::Replayed { status, body } => {
            let status = StatusCode::from_u16(status as u16).unwrap_or(StatusCode::OK);
            (
                status,
                [(axum::http::header::CONTENT_TYPE, "application/json")],
                body,
            )
                .into_response()
        }
        idempotency::IdempotencyResult::Conflict => (
            StatusCode::CONFLICT,
            "Idempotency key reused with different payload",
        )
            .into_response(),
    }
}

pub struct JgraphPartsForInsert {
    pub jobs: Vec<crate::repo::mutation::CreateJobInput>,
    pub deps: Vec<(Uuid, Uuid, api::object::JobDependencyKind)>,
}

// TODO: Struct for these values, too easy to flip memorymb/runtime_m for example
pub fn process_jgraph_for_insert(
    jgraph: &jgraph::Jgraph,
    jgraph_id: Uuid,
    defaults: &api::object::JgraphDefaults,
    parent_job_id: Option<Uuid>,
) -> Result<JgraphPartsForInsert, AppError> {
    // Track job uid to uuids
    let mut job_uid_to_id = HashMap::<String, Uuid>::new();
    for job in &jgraph.jobs {
        job_uid_to_id.insert(job.uid.clone(), Uuid::now_v7());
    }

    // Make an array of deps
    let mut deps = vec![];
    for job in &jgraph.jobs {
        for dep_uid in &job.dependencies.afterok {
            let job_id = *job_uid_to_id.get(&job.uid).ok_or(AppError::BadRequest(
                "Job dependency lhs references invalid job id".into(),
            ))?;
            let depends_on_job_id = *job_uid_to_id.get(dep_uid).ok_or(AppError::BadRequest(
                "Job dependency rhs references invalid job id".into(),
            ))?;
            deps.push((
                job_id,
                depends_on_job_id,
                crate::api::object::JobDependencyKind::AfterOk,
            ));
        }

        for dep_uid in &job.dependencies.after {
            let job_id = *job_uid_to_id.get(&job.uid).ok_or(AppError::BadRequest(
                "Job dependency lhs references invalid job id".into(),
            ))?;
            let depends_on_job_id = *job_uid_to_id.get(dep_uid).ok_or(AppError::BadRequest(
                "Job dependency rhs references invalid job id".into(),
            ))?;
            deps.push((
                job_id,
                depends_on_job_id,
                crate::api::object::JobDependencyKind::After,
            ));
        }
    }

    // Track which jobs will be blocked on insert
    let blocked_uids: HashSet<Uuid> = deps.iter().map(|(job_id, _, _)| *job_id).collect();

    // Produce input records from what the user provided
    let jobs = jgraph
        .jobs
        .iter()
        .map(|j| {
            let job_id = *job_uid_to_id.get(&j.uid).expect("Job ID not found");
            crate::repo::mutation::CreateJobInput {
                id: job_id,
                jgraph_id,
                parent_job_id,
                ready: !blocked_uids.contains(&job_id),
                uid: j.uid.clone(),
                label: j.label.clone(),
                split: j.split,
                bin: j.bin.clone(),
                image: defaults.image.to_string(), // FUTURE: from job if we add that
                max_memory_mb: j
                    .memory
                    // TODO: use bytesize
                    .map(|mb| mb * 1024) // jgraph uses gb
                    .unwrap_or(defaults.max_memory_mb),
                max_runtime_m: j.max_time.unwrap_or(defaults.max_runtime_m),
                max_reaps: defaults.max_job_reaps, // FUTURE: from job if we add that
                max_retries: defaults.max_retries, // FUTURE: from job if we add that
            }
        })
        .collect();

    Ok(JgraphPartsForInsert { jobs, deps })
}
