use crate::appimage::{self, AppImages};
use crate::client;
use typhon_common::Result;

pub async fn run(package: String) -> Result<()> {
    if appimage::is_appimage(&package) {
        AppImages::for_current_user()?.remove(&package)?;
    } else {
        let proxy = client::packages().await?;
        proxy.remove(&package).await.map_err(client::failed)?;
    }
    println!("Removed {package}");
    Ok(())
}
