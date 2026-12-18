mod command;
mod server;
mod queue;
mod http_server;
mod auth;
mod config;
mod power;

use typhon_common::init_logging;
use server::ControlServer;
use queue::CommandQueue;
use config::Config;
use auth::DeviceAuth;
use http_server::HttpServerState;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::task::JoinSet;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_logging("typhon-control");
    tracing::info!("Starting Typhon Remote Control Daemon");

    let ws_addr: SocketAddr = "0.0.0.0:9000".parse()?;
    let http_addr: SocketAddr = "0.0.0.0:3000".parse()?;

    // Load or create config with device token
    let cfg = Config::load_or_create().await?;
    tracing::info!("Device ID: {}", cfg.device_id);
    tracing::info!("Device Token: {}", cfg.device_token);
    tracing::info!("QR Code available at: http://localhost:3000/api/qr");

    let _queue = CommandQueue::load().await;
    let server = ControlServer::new_with_token(cfg.device_token.clone()).await?;

    // Set WoL MAC for wake functionality
    if let Some(ref mac) = cfg.wol_mac {
        unsafe {
            power::WOL_MAC = Some(mac.clone());
        }
        tracing::info!("WoL MAC configured: {}", mac);
    } else {
        tracing::warn!("No WoL MAC configured - wake will use fallback method");
    }

    let http_state = Arc::new(HttpServerState {
        device_token: cfg.device_token,
        device_id: cfg.device_id,
    });

    let mut tasks = JoinSet::new();

    // WebSocket server
    tasks.spawn({
        let server = server;
        async move {
            if let Err(e) = server.run(ws_addr).await {
                tracing::error!("WebSocket server error: {}", e);
            }
        }
    });

    // HTTP server for web UI
    tasks.spawn({
        let state = http_state.clone();
        async move {
            if let Err(e) = http_server::start_http_server(http_addr, state).await {
                tracing::error!("HTTP server error: {}", e);
            }
        }
    });

    tracing::info!("Listening on WebSocket: ws://0.0.0.0:9000");
    tracing::info!("Web UI available at: http://0.0.0.0:3000");

    // Wait for all tasks
    while let Some(result) = tasks.join_next().await {
        if let Err(e) = result {
            tracing::error!("Task error: {}", e);
        }
    }

    Ok(())
}
