use anyhow::Result;
use client::Client;
use config::Config;

mod client;
mod config;
mod run;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    let config = Config::load();
    let client = Client::new(&config.dispatcherd_url)?;
    config.command.run(&config, client.clone()).await?;
    Ok(())
}
