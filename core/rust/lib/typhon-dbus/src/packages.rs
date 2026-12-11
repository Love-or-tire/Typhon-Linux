use serde::{Deserialize, Serialize};
use zbus::dbus_interface;

/// Package information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub source: PackageSource,
}

/// Package source/backend
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PackageSource {
    Flatpak,
    Apt,
    AppImage,
    Android,
    Windows,
    Snap,
}

/// D-Bus interface for package management (io.typhon.Packages1)
#[dbus_interface(name = "io.typhon.Packages1")]
pub trait PackagesInterface {
    /// Search for packages
    async fn search(&self, query: &str) -> typhon_common::Result<Vec<PackageInfo>>;

    /// Install a package
    async fn install(&mut self, id: &str) -> typhon_common::Result<()>;

    /// Remove a package
    async fn remove(&mut self, id: &str) -> typhon_common::Result<()>;

    /// Get package information
    async fn get_info(&self, id: &str) -> typhon_common::Result<PackageInfo>;

    /// List installed packages
    async fn list_installed(&self) -> typhon_common::Result<Vec<PackageInfo>>;
}
