use super::utils::*;
use crate::repo::idempotency::*;
use crate::{AppError, AppState, api};
use axum::extract::{Json, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::Utc;
use std::collections::BTreeMap;
use uuid::Uuid;

pub async fn create_jgraph(
    State(app_state): State<AppState>,
    Json(req): Json<api::input::JgraphCreate>,
) -> Result<axum::response::Response, AppError> {
    let request_hash = hash_request(&req);
    let ttl = app_state.config.idempotency_expiration;
    let idempotency_key = req.idempotency_token.to_string();

    // Do prep work outside with_idempotency to avoid holding open transaction

    // For symmetry (always process jgraphs in a loop), add one instance with
    // empty vars if none were given
    let instance_vars = if req.instance_variables.is_empty() {
        vec![BTreeMap::new()]
    } else {
        req.instance_variables.clone()
    };

    let mut for_bulk_jgraphs: Vec<api::object::Jgraph> = vec![];
    let mut for_bulk_jobs: Vec<crate::repo::mutation::CreateJobInput> = vec![];
    let mut for_bulk_deps: Vec<(Uuid, Uuid, api::object::JobDependencyKind)> = vec![];

    for vars in &instance_vars {
        let mut jgraph = req.jgraph.clone();

        // Merge vars into jgraph.variables, with vars winning on conflict
        for (k, v) in vars {
            jgraph.variables.insert(k.clone(), v.clone());
        }

        // Push the variables into the jgraph fields
        jgraph
            .apply_variables()
            .map_err(|e| AppError::BadRequest(format!("Variable subst failed: {}", e)))?;

        if let Err(e) = jgraph.validate() {
            return Err(AppError::BadRequest(format!("Invalid jgraph: {e:?}")));
        }

        let jgraph_id = Uuid::now_v7();

        let mut parts = process_jgraph_for_insert(&jgraph, jgraph_id, &req.defaults, None)?;

        let object = api::object::Jgraph {
            id: jgraph_id,
            label: jgraph.label,
            priority: req.priority,
            // TODO: Clean this up, but I like jgraph object only having a non-option
            // Maybe remove default from db and just do a check.
            context: req.context.clone().unwrap_or("default".to_string()),
            defaults: req.defaults.clone(),
            state: api::object::JgraphState::Paused,
            created_at: Utc::now(),
            completed_at: None,
        };

        for_bulk_jgraphs.push(object);
        for_bulk_jobs.append(&mut parts.jobs);
        for_bulk_deps.append(&mut parts.deps);
    }

    let all_ids: Vec<_> = for_bulk_jgraphs.iter().map(|j| j.id).collect();

    let mut db = app_state.db_pool.get().await?;
    let tx = db.transaction().await?;

    // TODO: Clean this up: pass in the columns in bulk built up outside
    // of the tx above
    crate::repo::mutation::create_jgraphs(&tx, &for_bulk_jgraphs).await?;
    crate::repo::mutation::create_jobs(&tx, &for_bulk_jobs).await?;
    crate::repo::mutation::create_job_dependencies(&tx, &for_bulk_deps).await?;

    if req.start_immediately {
        // TODO: add bulk start with unnested ids
        // I'm not sure how I feel about a bulk start only:
        // - what if one fails to start, should the whole thing fail?
        // probably keep the single start, and add a bulk start that
        // we can use probably just here.
        for id in &all_ids {
            crate::repo::mutation::start_jgraph(&tx, *id).await?;
        }
    }

    let response = api::output::JgraphCreate { ids: all_ids };
    let status = StatusCode::CREATED;
    let body = serde_json::to_vec(&response)?;

    store_idempotency(
        &tx,
        &idempotency_key,
        &request_hash,
        status.as_u16() as i32,
        &body,
        chrono::Duration::from_std(ttl).map_err(|_| AppError::InternalError("Bad ttl".into()))?,
    )
    .await?;

    tx.commit().await?;

    Ok((status, body).into_response())
}
