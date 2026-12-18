use typhon_dbus::PackageInfo;
use zbus::fdo;

/// Main package management service (`io.typhon.Packages1`).
///
/// The backends are not written yet (RUST-PLAN P1, M3): every operation that
/// would need one answers `NotSupported` instead of pretending to succeed.
#[derive(Default)]
pub struct PackageService;

fn not_implemented<T>() -> fdo::Result<T> {
    Err(fdo::Error::NotSupported("not implemented yet".into()))
}

#[zbus::interface(name = "io.typhon.Packages1")]
impl PackageService {
    async fn search(&self, query: &str) -> fdo::Result<Vec<PackageInfo>> {
        tracing::debug!("Searching for packages: {query}");
        not_implemented()
    }

    async fn install(&mut self, id: &str) -> fdo::Result<()> {
        tracing::info!("Install request: {id}");
        not_implemented()
    }

    async fn remove(&mut self, id: &str) -> fdo::Result<()> {
        tracing::info!("Remove request: {id}");
        not_implemented()
    }

    async fn get_info(&self, id: &str) -> fdo::Result<PackageInfo> {
        tracing::debug!("Get info: {id}");
        not_implemented()
    }

    async fn list_installed(&self) -> fdo::Result<Vec<PackageInfo>> {
        tracing::debug!("Listing installed packages");
        not_implemented()
    }
}
