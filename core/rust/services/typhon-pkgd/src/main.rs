mod backends;
mod service;

use service::PackageService;
use typhon_common::{init_logging, Result};
use zbus::ConnectionBuilder;

#[tokio::main]
async fn main() -> Result<()> {
    init_logging("typhon-pkgd");
    tracing::info!("Starting Typhon Package Manager Daemon");

    let service = PackageService::new();

    let _connection = ConnectionBuilder::system()?
        .name("io.typhon.Packages1")?
        .serve_at("/io/typhon/Packages1", service)?
        .build()
        .await?;

    tracing::info!("D-Bus service registered: io.typhon.Packages1");

    // Keep the connection alive
    std::future::pending().await
}
