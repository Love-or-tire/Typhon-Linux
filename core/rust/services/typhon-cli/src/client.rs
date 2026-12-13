//! Connection to `typhon-pkgd` and output shared by the commands.

use typhon_common::{Result, TyphonError};
use typhon_dbus::{PackageInfo, PackageSource, PackagesProxy};

pub fn failed(e: zbus::Error) -> TyphonError {
    TyphonError::dbus(e.to_string())
}

pub async fn packages() -> Result<PackagesProxy<'static>> {
    let connection = zbus::Connection::system().await.map_err(failed)?;
    PackagesProxy::new(&connection).await.map_err(failed)
}

/// One line per package. Sources without a sandbox are labelled (RUST-PLAN section 7).
pub fn line(package: &PackageInfo) -> String {
    let note = match package.source {
        PackageSource::Apt | PackageSource::AppImage => "  (no sandbox)",
        _ => "",
    };
    format!(
        "{}\t{}\t{}{note}",
        package.id, package.version, package.name
    )
}
