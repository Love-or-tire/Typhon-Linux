use crate::client;
use typhon_common::Result;

pub async fn run(package: String) -> Result<()> {
    let proxy = client::packages().await?;
    let info = proxy.get_info(&package).await.map_err(client::failed)?;
    println!("{}", client::line(&info));
    Ok(())
}
