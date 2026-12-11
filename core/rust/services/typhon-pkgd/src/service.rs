use typhon_common::Result;
use typhon_dbus::packages::{PackageInfo, PackageSource, PackagesInterface};

/// Main package management service
pub struct PackageService {
    // TODO: backends, state
}

impl PackageService {
    pub fn new() -> Self {
        Self {}
    }
}

#[zbus::dbus_interface(name = "io.typhon.Packages1")]
impl PackagesInterface for PackageService {
    async fn search(&self, query: &str) -> Result<Vec<PackageInfo>> {
        tracing::debug!("Searching for packages: {}", query);
        // TODO: search across backends (flatpak, apt, appimage, etc.)
        Ok(Vec::new())
    }

    async fn install(&mut self, id: &str) -> Result<()> {
        tracing::info!("Install request: {}", id);
        // TODO: polkit check, determine backend, install
        Err(typhon_common::TyphonError::package("Not yet implemented"))
    }

    async fn remove(&mut self, id: &str) -> Result<()> {
        tracing::info!("Remove request: {}", id);
        // TODO: polkit check, determine backend, remove
        Err(typhon_common::TyphonError::package("Not yet implemented"))
    }

    async fn get_info(&self, id: &str) -> Result<PackageInfo> {
        tracing::debug!("Get info: {}", id);
        // TODO: search backends and return package info
        Err(typhon_common::TyphonError::package("Package not found"))
    }

    async fn list_installed(&self) -> Result<Vec<PackageInfo>> {
        tracing::debug!("Listing installed packages");
        // TODO: enumerate installed packages from all backends
        Ok(Vec::new())
    }
}

impl Default for PackageService {
    fn default() -> Self {
        Self::new()
    }
}
