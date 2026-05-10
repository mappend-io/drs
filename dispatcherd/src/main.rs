#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dispatcherd::start_dispatcherd().await
}
