//! Package backends. Each one handles the packages of one [`PackageSource`].
//!
//! AppImage files belong to one user, so `typhon` handles them itself and this root service
//! never writes into a home directory.

use async_trait::async_trait;
use typhon_common::Result;
use typhon_dbus::{PackageInfo, PackageSource};

pub mod flatpak;
pub mod packagekit;

/// Names given to a backend are already validated by `PackageRef::parse`.
#[async_trait]
pub trait Backend: Send + Sync {
    fn source(&self) -> PackageSource;
    async fn search(&self, query: &str) -> Result<Vec<PackageInfo>>;
    async fn install(&self, name: &str) -> Result<()>;
    async fn remove(&self, name: &str) -> Result<()>;
    async fn list_installed(&self) -> Result<Vec<PackageInfo>>;
    async fn info(&self, name: &str) -> Result<PackageInfo>;
    /// What has a newer version, after asking the repositories.
    async fn updates(&self) -> Result<Vec<PackageInfo>>;
    /// Installs all of those.
    async fn update_all(&self) -> Result<()>;
}
