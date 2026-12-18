use serde::{Deserialize, Serialize};

/// Commands that can be sent from phone/PC to control daemon
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ControlCommand {
    /// Search for packages
    #[serde(rename = "search")]
    Search { query: String },

    /// Install a package
    #[serde(rename = "install")]
    Install { package_id: String },

    /// Remove a package
    #[serde(rename = "remove")]
    Remove { package_id: String },

    /// List installed packages
    #[serde(rename = "list")]
    List,

    /// Run/launch a package
    #[serde(rename = "run")]
    Run { package_id: String },

    /// System diagnostics
    #[serde(rename = "doctor")]
    Doctor,

    /// System repair
    #[serde(rename = "fix")]
    Fix { action: String },

    /// Ping to check connection
    #[serde(rename = "ping")]
    Ping,

    /// Wake computer from sleep
    #[serde(rename = "wake")]
    Wake,

    /// Screen on (prevent sleep)
    #[serde(rename = "screen_on")]
    ScreenOn { duration_secs: u32 },
}

/// Response from control daemon
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlResponse {
    pub command_id: String,
    pub success: bool,
    pub data: Option<serde_json::Value>,
    pub error: Option<String>,
}

impl ControlResponse {
    pub fn ok(command_id: String, data: serde_json::Value) -> Self {
        Self {
            command_id,
            success: true,
            data: Some(data),
            error: None,
        }
    }

    pub fn error(command_id: String, error: String) -> Self {
        Self {
            command_id,
            success: false,
            data: None,
            error: Some(error),
        }
    }
}
