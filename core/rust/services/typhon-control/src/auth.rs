use sha2::{Sha256, Digest};
use crate::command::ControlCommand;

/// Command authorization level
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandLevel {
    Info,      // ping, list, doctor
    Install,   // install, remove
    Execute,   // run, fix
}

impl CommandLevel {
    pub fn from_command(cmd: &ControlCommand) -> Self {
        match cmd {
            ControlCommand::Ping | ControlCommand::List | ControlCommand::Doctor => {
                CommandLevel::Info
            }
            ControlCommand::Install | ControlCommand::Remove => {
                CommandLevel::Install
            }
            ControlCommand::Run | ControlCommand::Fix { .. } => {
                CommandLevel::Execute
            }
            ControlCommand::Search => CommandLevel::Info,
        }
    }

    pub fn level_value(&self) -> u8 {
        match self {
            CommandLevel::Info => 1,
            CommandLevel::Install => 2,
            CommandLevel::Execute => 3,
        }
    }
}

/// Device token auth
pub struct DeviceAuth {
    // Format: "device-key:<device-id>:<timestamp-hash>"
    device_tokens: Vec<String>,
    access_level: CommandLevel,
}

impl DeviceAuth {
    pub fn new_local() -> Self {
        Self {
            device_tokens: vec!["local-dev-key".to_string()],
            access_level: CommandLevel::Execute,
        }
    }

    pub fn new_restricted(access_level: CommandLevel) -> Self {
        Self {
            device_tokens: vec![],
            access_level,
        }
    }

    /// Generate device token (for pairing)
    pub fn generate_token(device_id: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(device_id.as_bytes());
        hasher.update(uuid::Uuid::new_v4().to_string().as_bytes());
        format!("tk_{}", hex::encode(hasher.finalize())[..16].to_string())
    }

    /// Verify token from client
    pub fn verify_token(&self, token: &str) -> bool {
        self.device_tokens.contains(&token.to_string())
    }

    /// Check if command is allowed
    pub fn can_execute(&self, cmd: &ControlCommand) -> bool {
        let cmd_level = CommandLevel::from_command(cmd);
        cmd_level.level_value() <= self.access_level.level_value()
    }

    /// Add device token (pairing)
    pub fn add_device(&mut self, token: String) {
        if !self.device_tokens.contains(&token) {
            self.device_tokens.push(token);
        }
    }
}
