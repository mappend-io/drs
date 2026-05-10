pub mod jgraph;
pub mod job;
pub mod job_dependencies;

pub use jgraph::Jgraph;
pub use job::Job;
pub use job_dependencies::JobDependencies;

fn default<T: Default + PartialEq>(t: &T) -> bool {
    *t == Default::default()
}
