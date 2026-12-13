use crate::client;
use typhon_common::Result;

pub async fn run(query: String) -> Result<()> {
    let proxy = client::packages().await?;
    for package in proxy.search(&query).await.map_err(client::failed)? {
        println!("{}", client::line(&package));
    }
    Ok(())
}
