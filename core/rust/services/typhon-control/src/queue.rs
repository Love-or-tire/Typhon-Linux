use crate::command::ControlCommand;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Local command queue for offline operation
pub struct CommandQueue {
    queue: Arc<Mutex<Vec<QueuedCommand>>>,
}

pub struct QueuedCommand {
    pub id: String,
    pub command: ControlCommand,
    pub timestamp: std::time::SystemTime,
    pub retries: u32,
}

impl CommandQueue {
    pub fn new() -> Self {
        Self {
            queue: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Add command to queue
    pub async fn enqueue(&self, id: String, command: ControlCommand) {
        let mut q = self.queue.lock().await;
        q.push(QueuedCommand {
            id,
            command,
            timestamp: std::time::SystemTime::now(),
            retries: 0,
        });
        tracing::debug!("Command queued, total: {}", q.len());
    }

    /// Get next command to execute
    pub async fn dequeue(&self) -> Option<QueuedCommand> {
        let mut q = self.queue.lock().await;
        q.pop()
    }

    /// Sync all queued commands (when connection restored)
    pub async fn sync_all(&self) {
        let q = self.queue.lock().await;
        tracing::info!("Syncing {} queued commands", q.len());
        // TODO: Send all to server
    }
}
