use crate::Job;
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

#[derive(Clone, Debug, Default, Deserialize, Serialize, Hash)]
pub struct Jgraph {
    /// Required. Subject to replacement by self.variables.
    pub label: String,

    /// Required.
    pub jobs: Vec<Job>,

    /// Optional.
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
}

impl Jgraph {
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errs = vec![];

        if self.jobs.is_empty() {
            errs.push("Jobs must not be empty".to_string());
        }

        let mut seen_uids = BTreeSet::new();
        let mut duplicate_uids = BTreeSet::new();
        let mut seen_labels = BTreeSet::new();
        let mut duplicate_labels = BTreeSet::new();

        self.jobs.iter().for_each(|j| {
            if j.uid.is_empty() {
                errs.push("Empty job uid".to_string());
            }

            if j.label.is_empty() {
                errs.push("Empty job label".to_string());
            }

            if j.bin.is_empty() {
                errs.push("Empty job bin".to_string());
            }

            if seen_uids.contains(&j.uid) {
                duplicate_uids.insert(j.uid.clone());
            }
            seen_uids.insert(j.uid.clone());

            if seen_labels.contains(&j.label) {
                duplicate_labels.insert(j.label.clone());
            }
            seen_labels.insert(j.label.clone());
        });

        for uid in duplicate_uids {
            errs.push(format!("Jgraph has duplicate job uid: {}", uid));
        }

        for label in duplicate_labels {
            errs.push(format!("Jgraph has duplicate job labels: {}", label));
        }

        // Make sure job dependencies are valid
        for j in &self.jobs {
            for dep in &j.dependencies.after {
                if !seen_uids.contains(dep) {
                    errs.push(format!(
                        "Job '{}' has unknown 'after' dependency: {}",
                        j.uid, dep
                    ));
                }
            }
            for dep in &j.dependencies.afterok {
                if !seen_uids.contains(dep) {
                    errs.push(format!(
                        "Job '{}' has unknown 'afterok' dependency: {}",
                        j.uid, dep
                    ));
                }
            }
        }

        // If it's a problematic graph already, bail now
        if !errs.is_empty() {
            return Err(errs);
        }

        // Check for cycles using Kahn's algorithm
        {
            let mut in_degree = std::collections::HashMap::new();
            let mut graph = std::collections::HashMap::new();

            for uid in &seen_uids {
                in_degree.insert(uid.clone(), 0);
                graph.insert(uid.clone(), vec![]);
            }

            for j in &self.jobs {
                for dep in j
                    .dependencies
                    .after
                    .iter()
                    .chain(j.dependencies.afterok.iter())
                {
                    // j depends on dep, so edge is dep -> j
                    graph.get_mut(dep).unwrap().push(j.uid.clone());
                    *in_degree.get_mut(&j.uid).unwrap() += 1;
                }
            }

            let mut queue = std::collections::VecDeque::new();
            for (uid, &degree) in &in_degree {
                if degree == 0 {
                    queue.push_back(uid.clone());
                }
            }

            let mut visited_count = 0;
            while let Some(uid) = queue.pop_front() {
                visited_count += 1;
                if let Some(neighbors) = graph.get(&uid) {
                    for neighbor in neighbors {
                        let degree = in_degree.get_mut(neighbor).unwrap();
                        *degree -= 1;
                        if *degree == 0 {
                            queue.push_back(neighbor.clone());
                        }
                    }
                }
            }

            if visited_count != seen_uids.len() {
                errs.push("Jgraph contains dependency cycles".to_string());
            }
        }

        if !errs.is_empty() { Err(errs) } else { Ok(()) }
    }

    pub fn apply_variables(&mut self) -> Result<(), shellexpand::LookupError<String>> {
        self.label = Self::subst(&self.label, &self.variables)?;
        for job in &mut self.jobs {
            job.label = Self::subst(&job.label, &self.variables)?;
            job.bin = Self::subst(&job.bin, &self.variables)?;
        }
        Ok(())
    }

    fn subst(
        input: &str,
        vars: &BTreeMap<String, String>,
    ) -> Result<String, shellexpand::LookupError<String>> {
        shellexpand::env_with_context(input, |var: &str| {
            vars.get(var)
                .map(|v| Some(Cow::Owned(v.clone())))
                .ok_or(format!("Unknown variable: {var}"))
        })
        .map(|c| c.into_owned())
    }
}
