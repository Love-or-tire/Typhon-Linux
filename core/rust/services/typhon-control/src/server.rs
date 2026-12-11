use std::net::SocketAddr;
use crate::command::{ControlCommand, ControlResponse};

/// WebSocket server for remote control
pub struct ControlServer {
    // TODO: D-Bus connection to typhon-pkgd
    // TODO: Command queue
}

impl ControlServer {
    pub async fn new() -> anyhow::Result<Self> {
        tracing::debug!("Initializing ControlServer");
        Ok(Self {})
    }

    /// Run the WebSocket server
    pub async fn run(&self, addr: SocketAddr) -> anyhow::Result<()> {
        // TODO: Listen on WebSocket port
        // TODO: Accept connections from phone/PC
        // TODO: Route commands to D-Bus services
        // TODO: Handle offline queue sync

        tracing::info!("ControlServer running on {}", addr);

        // Keep server alive
        std::future::pending().await
    }

    /// Process a command from client
    async fn process_command(&self, cmd: ControlCommand) -> ControlResponse {
        tracing::debug!("Processing command: {:?}", cmd);
        // TODO: Route to appropriate service
        ControlResponse::error("0".to_string(), "Not implemented".to_string())
    }
}
