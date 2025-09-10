use anyhow::Result;
use rmcp::ServiceExt;
use rmcp::transport::stdio;
use tracing_subscriber::EnvFilter;

use crate::models::Weather;

mod models;
mod utils;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive(tracing::Level::DEBUG.into()))
        .with_writer(std::io::stderr)
        .with_ansi(true)
        .init();
    tracing::info!("Starting MCP server...");
    let service = Weather::new().serve(stdio()).await.inspect_err(|err| {
        tracing::error!("serving error: {:?}", err);
    })?;
    service.waiting().await?;
    Ok(())
}
