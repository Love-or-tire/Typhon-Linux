mod command;
mod server;
mod queue;

use typhon_common::init_logging;
use server::ControlServer;
use std::net::SocketAddr;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_logging("typhon-control");
    tracing::info!("Starting Typhon Remote Control Daemon");

    let addr: SocketAddr = "127.0.0.1:9000".parse()?;
    let server = ControlServer::new().await?;

    tracing::info!("Listening on WebSocket: ws://{}", addr);
    server.run(addr).await?;

    Ok(())
}
