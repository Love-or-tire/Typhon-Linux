use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

/// Package information
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct PackageInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub source: PackageSource,
}

/// Package source/backend
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type, PartialEq, Eq)]
pub enum PackageSource {
    Flatpak,
    Apt,
    AppImage,
    Android,
    Windows,
    Snap,
}

/// Client side of the package management interface served by `typhon-pkgd`.
#[zbus::proxy(
    interface = "io.typhon.Packages1",
    default_service = "io.typhon.Packages1",
    default_path = "/io/typhon/Packages1"
)]
pub trait Packages {
    /// Search for packages
    fn search(&self, query: &str) -> zbus::Result<Vec<PackageInfo>>;

    /// Install a package
    fn install(&self, id: &str) -> zbus::Result<()>;

    /// Remove a package
    fn remove(&self, id: &str) -> zbus::Result<()>;

    /// Get package information
    fn get_info(&self, id: &str) -> zbus::Result<PackageInfo>;

    /// List installed packages
    fn list_installed(&self) -> zbus::Result<Vec<PackageInfo>>;
}
