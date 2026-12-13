//! Typhon D-Bus service interfaces using zbus

pub mod packages;
pub mod share;

pub use packages::{PackageInfo, PackageRef, PackageSource, PackagesProxy};
pub use share::ShareProxy;

/// Base trait for all Typhon services
#[async_trait::async_trait]
pub trait TyphonService: Send + Sync {
    /// Start the service
    async fn start(&mut self) -> typhon_common::Result<()>;

    /// Stop the service
    async fn stop(&mut self) -> typhon_common::Result<()>;
}
