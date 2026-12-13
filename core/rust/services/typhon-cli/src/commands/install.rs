use crate::appimage::{self, AppImages};
use crate::client;
use std::path::Path;
use typhon_common::Result;

pub async fn run(package: String) -> Result<()> {
    if appimage::is_appimage(&package) {
        let id = AppImages::for_current_user()?.add(Path::new(&package))?;
        println!("Added {id} (no sandbox)");
        return Ok(());
    }
    let proxy = client::packages().await?;
    proxy.install(&package).await.map_err(client::failed)?;
    println!("Installed {package}");
    Ok(())
}
