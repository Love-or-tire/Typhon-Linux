//! Typhon common utilities: logging, config, error handling

pub mod error;
pub mod logging;

pub use error::TyphonError;

/// Initialize logging with the given service name
pub fn init_logging(service: &str) {
    logging::init(service);
}

/// Shared result type for Typhon services
pub type Result<T> = std::result::Result<T, TyphonError>;
