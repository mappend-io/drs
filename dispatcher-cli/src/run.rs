use crate::client::Client;
use crate::config::*;
use anyhow::{Context, Result, bail};
use dispatcherd::api;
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
        }
    }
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
