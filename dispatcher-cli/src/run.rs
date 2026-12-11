use crate::client::Client;
use crate::config::*;
use anyhow::{Context, Result, bail};
use dispatcherd::api;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

impl Commands {
    pub async fn run(&self, config: &Config, client: Client) -> Result<()> {
        match self {
            Self::Context { command } => command.run(config, client.clone()).await,
            Self::Jgraph { command } => command.run(config, client.clone()).await,
        }
    }
}

impl ContextCommands {
    pub async fn run(&self, _config: &Config, client: Client) -> Result<()> {
        match self {
            ContextCommands::Start { name } => {
                let res = client.start_context(name).await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            ContextCommands::Pause { name, immediate } => {
                let res = client
                    .pause_context(
                        name,
                        api::input::JgraphPause {
                            immediate: *immediate,
                        },
                    )
                    .await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            ContextCommands::Get { name } => {
                let res = client.get_context(name).await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            ContextCommands::List => {
                let res = client.get_contexts().await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            ContextCommands::SetPriority { name, priority } => {
                let res = client
                    .prioritize_context(
                        name,
                        api::input::JgraphPrioritize {
                            priority: *priority,
                        },
                    )
                    .await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            ContextCommands::Delete { name } => {
                let res = client.delete_context(name).await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            ContextCommands::RemoveFailed {
                name,
                dry_run,
                json,
                batch_size,
            } => remove_failed(&client, name, *dry_run, *json, *batch_size).await,
        }
    }
}

/// Removes a context's failed jgraphs a batch at a time, so no request runs long. Each batch's
/// labels go to stdout as soon as it's committed; only labels go there, so stdout can be used
/// as a tokens file. Progress and the summary go to stderr.
async fn remove_failed(
    client: &Client,
    name: &str,
    dry_run: bool,
    json: bool,
    batch_size: i64,
) -> Result<()> {
    // Ctrl-C stops after the batch in flight rather than killing the process, because the server
    // may already have removed that batch and its labels must still be written. A second Ctrl-C
    // quits at once.
    let stop = Arc::new(AtomicBool::new(false));
    if !dry_run {
        let stop = stop.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                stop.store(true, Ordering::SeqCst);
                eprintln!(
                    "Stopping after the current batch. Press Ctrl-C again to quit now, but that \
                     batch's labels may then be lost."
                );
                if tokio::signal::ctrl_c().await.is_ok() {
                    // End the labels line, so files from separate runs can be joined safely
                    println!();
                    std::process::exit(130);
                }
            }
        });
    }

    let mut removed = Vec::new(); // kept only for --json
    let mut removed_count = 0;
    let (last, stopped) = loop {
        let res = client
            .remove_failed_context(
                name,
                api::input::ContextRemoveFailed {
                    dry_run,
                    // A dry run changes nothing, so it lists them all in one request
                    limit: (!dry_run).then_some(batch_size),
                },
            )
            .await;
        let res = match res {
            Ok(res) => res,
            Err(e) if dry_run => return Err(e),
            Err(e) => {
                if removed_count > 0 && !json {
                    println!();
                }
                return Err(e.context(format!(
                    "Stopped after removing {removed_count} failed jgraphs. If the last request \
                     reached the server, it may have removed a batch whose labels weren't \
                     received; dispatcherd logs the labels of every batch it removes."
                )));
            }
        };

        if !json && !res.removed.is_empty() {
            let labels = res
                .removed
                .iter()
                .map(|j| j.label.as_str())
                .collect::<Vec<_>>()
                .join("|");
            let sep = if removed_count > 0 { "|" } else { "" };
            let mut stdout = std::io::stdout();
            write!(stdout, "{sep}{labels}")?;
            stdout.flush()?;
        }
        removed_count += res.removed.len();

        let finished = dry_run || res.removed.is_empty() || res.remaining == 0;
        let stopped = !finished && stop.load(Ordering::SeqCst);
        if finished || stopped {
            if json {
                removed.extend(res.removed.iter().cloned());
            }
            break (res, stopped);
        }
        eprintln!(
            "Removed {removed_count} failed jgraphs, {} to go",
            res.remaining
        );
        if json {
            removed.extend(res.removed);
        }
    };

    if json {
        let res = api::output::ContextRemoveFailed { removed, ..last };
        println!("{}", serde_json::to_string_pretty(&res)?);
    } else if removed_count > 0 {
        println!();
    }

    eprintln!(
        "{} {removed_count} failed jgraphs from context {name}",
        if dry_run { "Would remove" } else { "Removed" },
    );
    if stopped {
        bail!(
            "Stopped by Ctrl-C with {} failed jgraphs still in the context",
            last.remaining
        );
    }
    if last.failing_count > 0 {
        eprintln!(
            "Left {} jgraphs that are still failing; run this again once they've settled",
            last.failing_count
        );
    }
    Ok(())
}

impl JgraphCommands {
    pub async fn run(&self, _config: &Config, client: Client) -> Result<()> {
        match self {
            Self::Dispatch(args) => {
                // Read the jgraph file content
                let content = tokio::fs::read_to_string(&args.jgraph_file)
                    .await
                    .with_context(|| {
                        format!("Failed to read jgraph file: {:?}", args.jgraph_file)
                    })?;

                // Parse into jgraph::Jgraph
                let jgraph: jgraph::Jgraph = serde_json::from_str(&content).with_context(|| {
                    format!("Failed to deserialize jgraph file: {:?}", args.jgraph_file)
                })?;

                if let Err(e) = jgraph.validate() {
                    bail!("Jgraph {:?} is not valid: {e:?}", args.jgraph_file);
                }

                // Read the instance variables
                let instance_variables = if let Some(vars) = &args.vars {
                    vars.materialize().await?
                } else {
                    vec![]
                };

                // Make the request
                let res = client
                    .create_jgraph(api::input::JgraphCreate {
                        idempotency_token: Uuid::now_v7(),
                        context: args.context.clone(),
                        jgraph,
                        priority: args.priority,
                        defaults: api::object::JgraphDefaults {
                            image: args.default_image.clone(),
                            max_memory_mb: args.default_max_memory_mb,
                            max_runtime_m: args.default_max_runtime_m,
                            max_retries: args.default_max_retries,
                            max_job_reaps: args.max_job_reaps,
                        },
                        start_immediately: args.now,
                        instance_variables,
                    })
                    .await?;

                // Print result
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");

                Ok(())
            }
            JgraphCommands::Start { id } => {
                let res = client.start_jgraph(*id).await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            JgraphCommands::Pause { id, immediate } => {
                let res = client
                    .pause_jgraph(
                        *id,
                        api::input::JgraphPause {
                            immediate: *immediate,
                        },
                    )
                    .await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            JgraphCommands::Get { id } => {
                let res = client.get_jgraph(*id).await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            JgraphCommands::List { context: _ } => {
                todo!()
            }
            JgraphCommands::SetPriority { id, priority } => {
                let res = client.prioritize_jgraph(*id, *priority).await?;
                let json = serde_json::to_string_pretty(&res)?;
                println!("{json}");
                Ok(())
            }
            JgraphCommands::Delete { id } => {
                client.delete_jgraph(*id).await?;
                println!("{{}}");
                Ok(())
            }
        }
    }
}
