use super::utils::*;
use crate::{AppError, AppState, api, repo};
use axum::extract::{Multipart, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;

pub async fn return_job(
    State(app_state): State<AppState>,
    Path(token): Path<uuid::Uuid>,
    mut multipart: Multipart,
    // TODO: Make these signatures return Result<api_types::..Response, AppERror>
    // instead, which means updating idempotency response helper to be generic
) -> Result<axum::response::Response, AppError> {
    let mut db = app_state.db_pool.get().await?;

    // Make sure it's a legit token before doing anything else.
    // We have to lookup the jgraph to get the defaults to apply them to the split result.
    let (running_job, jgraph) = async {
        let tx = db.transaction().await?;

        let running_job = repo::query::get_running_job(&tx, token)
            .await?
            .ok_or(AppError::NotFound)?;

        let jgraph = repo::query::get_jgraph(&tx, running_job.jgraph_id)
            .await?
            .ok_or(AppError::NotFound)?;

        Ok::<_, AppError>((running_job, jgraph))
    }
    .await?;

    // Return the database connection to the pool while we wait for network IO
    drop(db);

    // TODO: Review the types on this, we don't want copy it if we don't have to
    // SHIPTODO: axum manage max size limits
    let mut stdout_zst: Option<bytes::Bytes> = None;
    let mut stderr_zst: Option<bytes::Bytes> = None;
    let mut stderr_tail: Option<String> = None;
    let mut split_jgraph: Option<jgraph::Jgraph> = None;
    let mut metadata: Option<api::input::JobReturn> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?
    {
        let name = field
            .name()
            .ok_or_else(|| AppError::BadRequest("Missing field name".into()))?
            .to_string();
        let data = field
            .bytes()
            .await
            .map_err(|e| AppError::BadRequest(e.to_string()))?;

        if name == "stdout" {
            stdout_zst = Some(data);
        } else if name == "stderr" {
            stderr_zst = Some(data);
        } else if name == "stderr_tail" {
            stderr_tail = Some(String::from_utf8_lossy(&data).into());
        } else if name == "split_jgraph" {
            split_jgraph = serde_json::from_slice(&data)
                .map_err(|_| AppError::Other("Invalid split jgraph".into()))?;
        } else if name == "metadata" {
            metadata = Some(
                serde_json::from_slice(&data)
                    .map_err(|_| AppError::Other("Invalid return job metadata".into()))?,
            );
        }
    }

    let metadata =
        metadata.ok_or_else(|| AppError::BadRequest("No metatata in multipart request".into()))?;

    tracing::trace!("Return job metadata: {metadata:?}, stderr_tail={stderr_tail:?}");

    let mut stdout_zst_path: Option<String> = None;
    if let Some(stdout_zst) = stdout_zst {
        stdout_zst_path = app_state
            .log_store
            .store(
                running_job.jgraph_id,
                running_job.job_id,
                running_job.id,
                "stdout",
                stdout_zst,
            )
            .await?;
    }

    let mut stderr_zst_path: Option<String> = None;
    if let Some(stderr_zst) = stderr_zst {
        stderr_zst_path = app_state
            .log_store
            .store(
                running_job.jgraph_id,
                running_job.job_id,
                running_job.id,
                "stderr",
                stderr_zst,
            )
            .await?;
    }

    let mut db = app_state.db_pool.get().await?;

    let res: Result<_, AppError> = match metadata.outcome {
        api::input::JobReturnOutcome::Success => {
            let split_jobs = split_jgraph
                .map(|split_jgraph| {
                    // TODO: Deal with variables that the split job might've emitted, resolve them.
                    let parts = process_jgraph_for_insert(
                        &split_jgraph,
                        running_job.jgraph_id,
                        &jgraph.defaults,
                        Some(running_job.job_id),
                    )?;

                    Ok::<_, AppError>(crate::repo::mutation::SplitJobs {
                        jobs: parts.jobs,
                        deps: parts.deps,
                    })
                })
                .transpose()?;

            let tx = db.transaction().await?;
            crate::repo::mutation::return_successful_job(
                &tx,
                token,
                &metadata,
                split_jobs,
                &stdout_zst_path,
            )
            .await?;
            tx.commit().await?;

            Ok(StatusCode::OK)
        }
        api::input::JobReturnOutcome::Failure(_) => {
            let tx = db.transaction().await?;
            crate::repo::mutation::return_failed_job(
                &tx,
                token,
                &metadata,
                &stdout_zst_path,
                &stderr_zst_path,
                &stderr_tail.unwrap_or("".into()),
            )
            .await?;
            tx.commit().await?;

            Ok(StatusCode::OK)
        }
    };

    Ok(res.into_response())
}
