use crate::command::ControlCommand;
use std::sync::Arc;
use tokio::sync::Mutex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const QUEUE_FILE: &str = "typhon-control-queue.json";

/// Local command queue for offline operation
pub struct CommandQueue {
    queue: Arc<Mutex<Vec<QueuedCommand>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueuedCommand {
    pub id: String,
    pub command: ControlCommand,
    pub timestamp: i64,
    pub retries: u32,
}

impl CommandQueue {
    pub fn new() -> Self {
        Self {
            queue: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Add command to queue and persist to disk
    pub async fn enqueue(&self, id: String, command: ControlCommand) {
        let mut q = self.queue.lock().await;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        q.push(QueuedCommand {
            id,
            command,
            timestamp: now,
            retries: 0,
        });

        tracing::debug!("Command queued, total: {}", q.len());
        let _ = Self::save_queue(&q).await;
    }

    /// Get next command to execute
    pub async fn dequeue(&self) -> Option<QueuedCommand> {
        let mut q = self.queue.lock().await;
        q.pop()
    }

    /// Load queue from disk on startup
    pub async fn load() -> Self {
        let queue = if let Ok(content) = tokio::fs::read_to_string(QUEUE_FILE).await {
            match serde_json::from_str::<Vec<QueuedCommand>>(&content) {
                Ok(q) => {
                    tracing::info!("Loaded {} queued commands from disk", q.len());
                    q
                }
                Err(e) => {
                    tracing::warn!("Failed to parse queue file: {}", e);
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        Self {
            queue: Arc::new(Mutex::new(queue)),
        }
    }

    /// Save queue to disk
    async fn save_queue(queue: &[QueuedCommand]) -> anyhow::Result<()> {
        let json = serde_json::to_string_pretty(queue)?;
        tokio::fs::write(QUEUE_FILE, json).await?;
        Ok(())
    }

    /// Sync all queued commands (when connection restored)
    pub async fn sync_all(&self) {
        let q = self.queue.lock().await;
        tracing::info!("Syncing {} queued commands", q.len());
    }
}
