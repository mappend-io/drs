use anyhow::{Context, Result, anyhow};
use clap::{Args, Parser, Subcommand};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone, Debug, Parser)]
#[command(name = "dispatcher-cli")]
#[command(about = "DRS dispatcher client")]
pub struct Config {
    /// dispatcherd server URL
    #[arg(long, env = "DISPATCHERD_URL", default_value = "http://localhost:3000")]
    pub dispatcherd_url: String,

    /// Log level
    #[arg(long, env = "RUST_LOG", default_value = concat!(env!("CARGO_PKG_NAME"), "=info"))]
    pub log_level: String,

    /// Use pretty logging instead of JSON
    #[arg(long, env = "PRETTY_LOG")]
    pub pretty_log: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Clone, Debug, Subcommand)]
pub enum Commands {
    Context {
        #[command(subcommand)]
        command: ContextCommands,
    },
    Jgraph {
        #[command(subcommand)]
        command: JgraphCommands,
    },
}

#[derive(Clone, Debug, Subcommand)]
pub enum ContextCommands {
    Start {
        name: String,
    },
    Pause {
        name: String,
        #[arg(long, default_value_t = false, aliases = ["immediately, now"])]
        immediate: bool,
    },
    Get {
        name: String,
    },
    List,
    SetPriority {
        name: String,
        priority: i64,
    },
    /// Remove the context's failed jgraphs and print their labels as a|b|c, ready to re-dispatch
    /// with --vars s2:...,tokens=@<file>. Jgraphs still failing are left in place.
    ///
    /// Labels are written as each batch is removed, so redirect stdout to a file: if the command
    /// is interrupted, the file still holds every label removed so far.
    RemoveFailed {
        name: String,
        /// List the failed jgraphs without removing them
        #[arg(long)]
        dry_run: bool,
        /// Print ids and labels as JSON instead of a|b|c, once all batches are done
        #[arg(long)]
        json: bool,
        /// Jgraphs to remove per request
        #[arg(long, default_value_t = 1000, value_parser = clap::value_parser!(i64).range(1..))]
        batch_size: i64,
    },
    Delete {
        name: String,
    },
}

#[derive(Clone, Debug, Args)]
pub struct JgraphDispatchArgs {
    /// Path to Jgraph document
    pub jgraph_file: PathBuf,

    /// Instance variables source to dispatch jgraphs in bulk
    ///
    ///   None: only a single jgraph will be dispatched with no extra variables assigned
    ///   --vars file:./vars.json (Expects an array of JSON objects, each will be applied to a new jgraph)
    ///   --vars s2:level=7,var_name=TOKEN,tokens=34694|6018c (S2 L7's)
    ///   --vars s2:level=7,var_name=TOKEN,tokens=x (whole world at S2 L7)
    ///   --vars s2:level=7,var_name=TOKEN,tokens=@FILE (tokens read from FILE, separated by | or whitespace)
    #[allow(
        clippy::doc_markdown,
        reason = "clap prints this as --help text verbatim, so backticks would show"
    )]
    #[arg(long, value_parser = clap::value_parser!(VarsSource), verbatim_doc_comment)]
    pub vars: Option<VarsSource>,

    /// Optional context to assign to dispatched jgraphs
    #[arg(long)]
    pub context: Option<String>,

    #[arg(long, default_value_t = 0)]
    pub priority: i64,

    /// Default container image to use if not provided for a job
    #[arg(long)]
    pub default_image: String,

    /// Default memory ceiling to use if not provided for a job
    #[arg(long, default_value_t = 2048)]
    pub default_max_memory_mb: i32,

    /// Default runtime ceiling to use if not provided for a job
    #[arg(long, default_value_t = 60)]
    pub default_max_runtime_m: i32,

    /// Default max retries use if not provided for a job
    #[arg(long, default_value_t = 3)]
    pub default_max_retries: i32,

    /// Max orphan job reaps allowed for a job
    #[arg(long, default_value_t = 32)]
    pub max_job_reaps: i32,

    /// Start the jgraph immediately after dispatching
    #[arg(long, default_value_t = false)]
    pub now: bool,
}

#[derive(Clone, Debug, Subcommand)]
pub enum JgraphCommands {
    Dispatch(JgraphDispatchArgs),
    Start {
        id: Uuid,
    },
    Pause {
        id: Uuid,
        #[arg(long, default_value_t = false, aliases = ["immediately, now"])]
        immediate: bool,
    },
    Get {
        id: Uuid,
    },
    List {
        #[arg(long)]
        context: Option<String>,
    },
    SetPriority {
        id: Uuid,
        priority: i64,
    },
    Delete {
        id: Uuid,
    },
}

impl Config {
    pub fn load() -> Config {
        Config::parse()
    }
}

#[derive(Clone, Debug)]
pub enum VarsSource {
    File(PathBuf),
    S2 {
        level: i32,
        var_name: String,
        tokens: Vec<String>,
    },
}

impl VarsSource {
    pub async fn materialize(&self) -> Result<Vec<BTreeMap<String, String>>> {
        match self {
            VarsSource::File(file) => {
                let content = tokio::fs::read_to_string(file).await.with_context(|| {
                    format!("Failed to read instance variables file: {:?}", file)
                })?;
                serde_json::from_str(&content).with_context(|| {
                    format!("Failed to deserialize instance variables file: {:?}", file)
                })
            }
            VarsSource::S2 {
                level,
                var_name,
                tokens,
            } => {
                use s2::cellid::CellID;
                use std::collections::BTreeSet;

                let mut all_input_cellids = BTreeSet::<CellID>::new();
                for token in tokens {
                    let token = token.to_lowercase();
                    // Expand "x" to all root faces
                    if token == "x" {
                        for face in 0..6 {
                            all_input_cellids.insert(CellID::from_face(face));
                        }
                    } else {
                        let cell_id = CellID::from_token(&token);
                        if !cell_id.is_valid() {
                            return Err(anyhow!("Invalid token: {token}"));
                        }
                        all_input_cellids.insert(cell_id);
                    }
                }

                let mut all_cellids_at_level = BTreeSet::<CellID>::new();
                let target_level = *level as u64;
                for token in &all_input_cellids {
                    let token_level = token.level();

                    if token_level == target_level {
                        // Levels match, keep it as is
                        all_cellids_at_level.insert(*token);
                    } else if token_level > target_level {
                        // This token is finer than target, add the parent at target level
                        all_cellids_at_level.insert(token.parent(target_level));
                    } else {
                        // This token is coarser than target, expand it into many children
                        let begin = token.child_begin_at_level(target_level);
                        let end = token.child_end_at_level(target_level);
                        let mut c = begin;
                        while c != end {
                            all_cellids_at_level.insert(c);
                            c = c.next();
                        }
                    }
                }

                // Make a variables map for each covered cell using the user's var_name
                Ok(all_cellids_at_level
                    .iter()
                    .map(|c| {
                        // Add a 2-character hex shard to distribute across prefix space in s3, if needed
                        let token = c.to_token();
                        let shard =
                            format!("{:02x}", (dispatcherd::utils::splitmix64(c.0) >> 56) as u8);

                        let mut res = BTreeMap::new();
                        res.insert(var_name.to_string(), token);
                        res.insert(format!("{}_SHARD", var_name), shard);
                        res
                    })
                    .collect())
            }
        }
    }
}

impl FromStr for VarsSource {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (kind, rest) = s
            .split_once(':')
            .ok_or_else(|| format!("Expected 'kind:payload', got '{s}'"))?;

        match kind {
            "file" => Ok(VarsSource::File(PathBuf::from(rest))),
            "s2" => parse_s2(rest),
            other => Err(format!(
                "Unknown vars source '{other}', expected one of: file, s2"
            )),
        }
    }
}

fn parse_s2(payload: &str) -> Result<VarsSource, String> {
    // Payload looks like: level=10,var_name=token,tokens=89c25c|89c25d|89c25e
    // Use tokens=X to cover the whole world at the given level
    let mut level: Option<i32> = None;
    let mut var_name: Option<String> = None;
    let mut tokens: Option<Vec<String>> = None;

    for part in payload.split(',') {
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| format!("Expected 'key=value' in S2 payload, got '{part}'"))?;
        match k {
            "level" => {
                level = Some(v.parse().map_err(|e| format!("Invalid level '{v}': {e}"))?);
            }
            "var_name" => var_name = Some(v.to_string()),
            "tokens" => {
                tokens = Some(match v.strip_prefix('@') {
                    // A file, for token lists too long for one command-line argument
                    Some(path) => std::fs::read_to_string(path)
                        .map_err(|e| format!("Could not read tokens file '{path}': {e}"))?
                        .split(|c: char| c == '|' || c.is_whitespace())
                        .filter(|t| !t.is_empty())
                        .map(str::to_string)
                        .collect(),
                    None => v.split('|').map(str::to_string).collect(),
                });
            }
            other => return Err(format!("Unknown S2 key '{other}'")),
        }
    }

    Ok(VarsSource::S2 {
        level: level.ok_or("S2 source missing 'level='")?,
        var_name: var_name.ok_or("S2 source missing 'var_name='")?,
        tokens: tokens.ok_or("S2 source missing 'tokens='")?,
    })
}
