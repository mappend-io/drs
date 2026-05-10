use crate::{JobDependencies, default};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, Hash)]
pub struct Job {
    /// Required, must be unique in the context of its jgraph. Must be != "".
    pub uid: String,

    /// Required. Subject to jgraph variable expansion.
    pub label: String,

    /// Required. Must be != "". Subject to jgraph variable expansion.
    pub bin: String,

    /// Optional, defaults to false.
    #[serde(default, skip_serializing_if = "default")]
    pub split: bool,

    /// Optional, use system-default if not specified.
    #[serde(skip_serializing_if = "default")]
    pub memory: Option<i32>, // gigabytes

    /// Optional, use system-default if not specified.
    #[serde(skip_serializing_if = "default")]
    pub max_time: Option<i32>, // minutes

    /// Optional.
    #[serde(default, skip_serializing_if = "default")]
    pub dependencies: JobDependencies,
}

impl Job {
    pub fn dependency_count(&self) -> usize {
        self.dependencies.after.len() + self.dependencies.afterok.len()
    }

    pub fn all_dependencies(&self) -> impl Iterator<Item = (String, String, String)> + '_ {
        self.dependencies
            .afterok
            .iter()
            .map(|dep| (self.uid.clone(), dep.clone(), "afterok".to_string()))
            .chain(
                self.dependencies
                    .after
                    .iter()
                    .map(|dep| (self.uid.clone(), dep.clone(), "after".to_string())),
            )
    }

    // TODO: Add "bin with variables substituted" helper
}
