use crate::default;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize, Hash)]
pub struct JobDependencies {
    #[serde(default, skip_serializing_if = "default")]
    pub afterok: Vec<String>,

    #[serde(default, skip_serializing_if = "default")]
    pub after: Vec<String>,
}
