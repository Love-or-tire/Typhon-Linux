mod backends;
mod service;

use service::PackageService;
use typhon_common::{init_logging, Result, TyphonError};
use zbus::connection;

#[tokio::main]
async fn main() -> Result<()> {
    init_logging("typhon-pkgd");
    tracing::info!("Starting Typhon Package Manager Daemon");

    let dbus = |e: zbus::Error| TyphonError::dbus(e.to_string());
    let _connection = connection::Builder::system()
        .map_err(dbus)?
        .name("io.typhon.Packages1")
        .map_err(dbus)?
        .serve_at("/io/typhon/Packages1", PackageService)
        .map_err(dbus)?
        .build()
        .await
        .map_err(dbus)?;

    tracing::info!("D-Bus service registered: io.typhon.Packages1");

    // Keep the connection alive
    std::future::pending().await
}
