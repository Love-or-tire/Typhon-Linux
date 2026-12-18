use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::accept_async;
use futures::{SinkExt, StreamExt};
use uuid::Uuid;
use crate::command::{ControlCommand, ControlResponse};
use crate::queue::CommandQueue;
use crate::auth::DeviceAuth;
use crate::power;

/// WebSocket server for remote control
pub struct ControlServer {
    queue: Arc<CommandQueue>,
    auth: Arc<DeviceAuth>,
}

impl ControlServer {
    pub async fn new() -> anyhow::Result<Self> {
        Self::new_with_token("local-dev-key".to_string()).await
    }

    pub async fn new_with_token(token: String) -> anyhow::Result<Self> {
        tracing::debug!("Initializing ControlServer with device token");
        let mut auth = DeviceAuth::new_local();
        auth.add_device(token);
        Ok(Self {
            queue: Arc::new(CommandQueue::new()),
            auth: Arc::new(auth),
        })
    }

    /// Run the WebSocket server
    pub async fn run(&self, addr: SocketAddr) -> anyhow::Result<()> {
        let listener = TcpListener::bind(&addr).await?;
        tracing::info!("WebSocket server listening on ws://{}", addr);

        loop {
            let (socket, peer_addr) = listener.accept().await?;
            tracing::debug!("Client connected: {}", peer_addr);

            let queue = self.queue.clone();
            let auth = self.auth.clone();
            tokio::spawn(async move {
                if let Err(e) = Self::handle_client(socket, queue, auth).await {
                    tracing::error!("Client error: {}", e);
                }
            });
        }
    }

    async fn handle_client(
        socket: TcpStream,
        queue: Arc<CommandQueue>,
        auth: Arc<DeviceAuth>,
    ) -> anyhow::Result<()> {
        let ws_stream = accept_async(socket).await?;
        tracing::debug!("WebSocket connection established");

        let (mut ws_sender, mut ws_receiver) = ws_stream.split();
        let mut authenticated = false;

        while let Some(msg) = ws_receiver.next().await {
            match msg? {
                tokio_tungstenite::tungstenite::Message::Text(text) => {
                    if !authenticated {
                        if let Ok(auth_msg) = serde_json::from_str::<serde_json::Value>(&text) {
                            if let Some(token) = auth_msg.get("token").and_then(|v| v.as_str()) {
                                if auth.verify_token(token) {
                                    authenticated = true;
                                    let response = serde_json::json!({"type": "auth", "success": true});
                                    ws_sender.send(tokio_tungstenite::tungstenite::Message::Text(response.to_string())).await?;
                                    continue;
                                }
                            }
                        }
                        let error = serde_json::json!({"type": "auth", "success": false, "error": "Auth failed"});
                        ws_sender.send(tokio_tungstenite::tungstenite::Message::Text(error.to_string())).await?;
                        break;
                    }

                    match serde_json::from_str::<ControlCommand>(&text) {
                        Ok(cmd) => {
                            if !auth.can_execute(&cmd) {
                                let error_response = ControlResponse::error("0".to_string(), "Permission denied".to_string());
                                let response_json = serde_json::to_string(&error_response)?;
                                ws_sender.send(tokio_tungstenite::tungstenite::Message::Text(response_json)).await?;
                                continue;
                            }

                            let cmd_id = Uuid::new_v4().to_string();
                            queue.enqueue(cmd_id.clone(), cmd.clone()).await;

                            let response = Self::process_command(cmd).await;
                            let response_json = serde_json::to_string(&response)?;
                            ws_sender.send(tokio_tungstenite::tungstenite::Message::Text(response_json)).await?;
                        }
                        Err(e) => {
                            let error_response = ControlResponse::error("0".to_string(), format!("Invalid: {}", e));
                            let response_json = serde_json::to_string(&error_response)?;
                            ws_sender.send(tokio_tungstenite::tungstenite::Message::Text(response_json)).await?;
                        }
                    }
                }
                tokio_tungstenite::tungstenite::Message::Close(_) => {
                    tracing::debug!("Client closed connection");
                    break;
                }
                _ => {}
            }
        }

        Ok(())
    }

    async fn process_command(cmd: ControlCommand) -> ControlResponse {
        let cmd_id = Uuid::new_v4().to_string();
        tracing::debug!("Processing command: {:?}", cmd);

        match cmd {
            ControlCommand::Ping => {
                ControlResponse::ok(cmd_id, serde_json::json!({"status": "pong"}))
            }
            ControlCommand::Wake => {
                match power::wake_computer().await {
                    Ok(_) => ControlResponse::ok(cmd_id, serde_json::json!({"status": "waking"})),
                    Err(e) => ControlResponse::error(cmd_id, format!("Wake failed: {}", e)),
                }
            }
            ControlCommand::ScreenOn { duration_secs } => {
                match power::prevent_sleep(duration_secs).await {
                    Ok(_) => ControlResponse::ok(cmd_id, serde_json::json!({"status": "screen_on", "duration": duration_secs})),
                    Err(e) => ControlResponse::error(cmd_id, format!("Screen on failed: {}", e)),
                }
            }
            _ => {
                ControlResponse::error(cmd_id, "Not implemented".to_string())
            }
        }
    }
}
