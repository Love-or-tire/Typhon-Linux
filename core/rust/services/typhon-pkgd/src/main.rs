mod auth;
mod backends;
#[cfg(test)]
mod bus_tests;
mod service;

use auth::Polkit;
use backends::{flatpak::Flatpak, packagekit::PackageKit};
use service::PackageService;
use typhon_common::{init_logging, Result, TyphonError};
use zbus::{connection, Connection};

#[tokio::main]
async fn main() -> Result<()> {
    init_logging("typhon-pkgd");
    tracing::info!("Starting Typhon Package Manager Daemon");

    let dbus = |e: zbus::Error| TyphonError::dbus(e.to_string());
    let system = Connection::system().await.map_err(dbus)?;
    let service = PackageService::new(
        vec![Box::new(Flatpak), Box::new(PackageKit::new(system.clone()))],
        Box::new(Polkit::new(system)),
    );
    // Callers are served on a connection of their own, apart from the outgoing calls.
    let _connection = connection::Builder::system()
        .map_err(dbus)?
        .name("io.typhon.Packages1")
        .map_err(dbus)?
        .serve_at("/io/typhon/Packages1", service)
        .map_err(dbus)?
        .build()
        .await
        .map_err(dbus)?;

    tracing::info!("D-Bus service registered: io.typhon.Packages1");

    // Keep the connection alive
    std::future::pending().await
}
