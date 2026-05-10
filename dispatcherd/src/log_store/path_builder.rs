use chrono::Datelike;
use uuid::Uuid;

pub trait PathBuilder: Send + Sync {
    fn build(&self, jgraph_id: Uuid, job_id: Uuid, attempt_id: Uuid, stem: &str) -> String;
}

pub struct LocalPathBuilder {
    pub base_path: std::path::PathBuf,
}

impl PathBuilder for LocalPathBuilder {
    fn build(&self, jgraph_id: Uuid, job_id: Uuid, attempt_id: Uuid, stem: &str) -> String {
        let now = chrono::Utc::now();
        self.base_path
            .join(format!(
                "{}/{:02}/{:02}/{jgraph_id}/{job_id}/{attempt_id}/{stem}.zst",
                now.year(),
                now.month(),
                now.day(),
            ))
            .to_string_lossy()
            .to_string()
    }
}

pub struct S3PathBuilder {
    pub bucket: String,
    pub prefix: std::path::PathBuf,
}

impl PathBuilder for S3PathBuilder {
    fn build(&self, jgraph_id: Uuid, job_id: Uuid, attempt_id: Uuid, stem: &str) -> String {
        let key = self
            .prefix
            .join(format!("{jgraph_id}/{job_id}/{attempt_id}/{stem}.zst",))
            .to_string_lossy()
            .to_string();
        format!("s3://{}/{}", self.bucket, key)
    }
}
