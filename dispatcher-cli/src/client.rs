use anyhow::{Context, Result, anyhow};
use dispatcherd::api;
use uuid::Uuid;

#[derive(Clone)]
pub struct Client {
    pub client: reqwest::Client,
    pub dispatcherd_url: String,
}

// TODO: Add reqwest_retry
// TODO: Lift this out into a client crate
impl Client {
    pub fn new(dispatcherd_url: &str) -> Result<Self> {
        let client = reqwest::ClientBuilder::new()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;

        Ok(Self {
            client,
            dispatcherd_url: dispatcherd_url.to_string(),
        })
    }

    async fn handle_response<T: serde::de::DeserializeOwned>(
        &self,
        res: reqwest::Response,
        context: &str,
    ) -> Result<T> {
        let status = res.status();

        if status.is_success() {
            res.json::<T>().await.context(context.to_string())
        } else {
            let body = res
                .text()
                .await
                .unwrap_or_else(|_| "No error message".to_string());
            Err(anyhow!("Server error ({}): {}", status, body))
        }
    }

    async fn handle_empty_response(&self, res: reqwest::Response) -> Result<()> {
        let status = res.status();
        if status.is_success() {
            Ok(())
        } else {
            let body = res
                .text()
                .await
                .unwrap_or_else(|_| "No error message".to_string());
            Err(anyhow!("Server error ({}): {}", status, body))
        }
    }

    pub async fn get_contexts(&self) -> Result<Vec<String>> {
        let url = format!("{}/{}", self.dispatcherd_url, "api/v1/context");
        let res = self.client.get(url).send().await?;
        self.handle_response(res, "Could not list contexts").await
    }

    pub async fn get_context(&self, name: &str) -> Result<Vec<Uuid>> {
        let url = format!("{}/{}/{}", self.dispatcherd_url, "api/v1/context", name);
        let res = self.client.get(url).send().await?;
        self.handle_response(res, "Could not get context").await
    }

    pub async fn start_context(&self, name: &str) -> Result<Vec<Uuid>> {
        let url = format!(
            "{}/{}/{}/start",
            self.dispatcherd_url, "api/v1/context", name
        );
        let res = self.client.post(url).send().await?;
        self.handle_response(res, "Could not start context").await
    }

    pub async fn pause_context(
        &self,
        name: &str,
        req: api::input::JgraphPause,
    ) -> Result<Vec<Uuid>> {
        let url = format!(
            "{}/{}/{}/pause",
            self.dispatcherd_url, "api/v1/context", name
        );
        let res = self.client.post(url).json(&req).send().await?;
        self.handle_response(res, "Could not pause context").await
    }

    pub async fn prioritize_context(
        &self,
        name: &str,
        req: api::input::JgraphPrioritize,
    ) -> Result<api::output::ContextPrioritize> {
        let url = format!(
            "{}/{}/{}/prioritize",
            self.dispatcherd_url, "api/v1/context", name
        );
        let res = self.client.post(url).json(&req).send().await?;
        self.handle_response(res, "Could not pause context").await
    }

    pub async fn delete_context(&self, name: &str) -> Result<api::output::ContextDelete> {
        let url = format!("{}/{}/{}", self.dispatcherd_url, "api/v1/context", name);
        let res = self.client.delete(url).send().await?;
        self.handle_response(res, "Could not delete context").await
    }

    pub async fn remove_failed_context(
        &self,
        name: &str,
        req: api::input::ContextRemoveFailed,
    ) -> Result<api::output::ContextRemoveFailed> {
        let url = format!(
            "{}/{}/{}/remove_failed",
            self.dispatcherd_url, "api/v1/context", name
        );
        // A batch of jgraphs with many jobs each can take longer than the default timeout
        let res = self
            .client
            .post(url)
            .timeout(std::time::Duration::from_secs(120))
            .json(&req)
            .send()
            .await?;
        self.handle_response(res, "Could not remove failed jgraphs")
            .await
    }

    pub async fn create_jgraph(
        &self,
        req: api::input::JgraphCreate,
    ) -> Result<api::output::JgraphCreate> {
        let url = format!("{}/{}", self.dispatcherd_url, "api/v1/jgraph");
        let res = self.client.post(url).json(&req).send().await?;
        self.handle_response(res, "Could not create jgraph").await
    }

    pub async fn start_jgraph(&self, id: Uuid) -> Result<api::object::Jgraph> {
        let url = format!("{}/{}/{}/start", self.dispatcherd_url, "api/v1/jgraph", id);
        let res = self.client.post(url).send().await?;
        self.handle_response(res, "Could not start jgraph").await
    }

    pub async fn pause_jgraph(
        &self,
        id: Uuid,
        req: api::input::JgraphPause,
    ) -> Result<api::object::Jgraph> {
        let url = format!("{}/{}/{}/pause", self.dispatcherd_url, "api/v1/jgraph", id);
        let res = self.client.post(url).json(&req).send().await?;
        self.handle_response(res, "Could not pause jgraph").await
    }

    pub async fn get_jgraph(&self, id: Uuid) -> Result<api::object::Jgraph> {
        let url = format!("{}/{}/{}", self.dispatcherd_url, "api/v1/jgraph", id);
        let res = self.client.get(url).send().await?;
        self.handle_response(res, "Could not get jgraph").await
    }

    pub async fn prioritize_jgraph(&self, id: Uuid, priority: i64) -> Result<api::object::Jgraph> {
        let url = format!(
            "{}/{}/{}/prioritize",
            self.dispatcherd_url, "api/v1/jgraph", id
        );
        let res = self
            .client
            .post(url)
            .json(&api::input::JgraphPrioritize { priority })
            .send()
            .await?;
        self.handle_response(res, "Could not set priority").await
    }

    pub async fn delete_jgraph(&self, id: Uuid) -> Result<()> {
        let url = format!("{}/{}/{}", self.dispatcherd_url, "api/v1/jgraph", id);
        let res = self.client.delete(url).send().await?;
        self.handle_empty_response(res).await
    }
}
