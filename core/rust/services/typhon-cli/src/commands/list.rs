use crate::appimage::AppImages;
use crate::client;
use typhon_common::Result;

pub async fn run() -> Result<()> {
    // AppImages are listed first: they do not need the service.
    for package in AppImages::for_current_user()?.list()? {
        println!("{}", client::line(&package));
    }
    let proxy = client::packages().await?;
    for package in proxy.list_installed().await.map_err(client::failed)? {
        println!("{}", client::line(&package));
    }
    Ok(())
}
