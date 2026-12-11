use thiserror::Error;

/// Typhon service error types
#[derive(Error, Debug)]
pub enum TyphonError {
    #[error("D-Bus error: {0}")]
    DBusError(String),

    #[error("Package operation failed: {0}")]
    PackageError(String),

    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("Internal error: {0}")]
    Internal(String),
}

impl TyphonError {
    pub fn dbus(msg: impl Into<String>) -> Self {
        TyphonError::DBusError(msg.into())
    }

    pub fn package(msg: impl Into<String>) -> Self {
        TyphonError::PackageError(msg.into())
    }

    pub fn config(msg: impl Into<String>) -> Self {
        TyphonError::ConfigError(msg.into())
    }
}
