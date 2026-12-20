use std::process::Command;
use typhon_common::Result;

pub async fn run(query: String) -> Result<()> {
    let status = Command::new("apt-cache")
        .args(["search", &query])
        .status()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to run apt-cache search: {}", e)))?;
    if !status.success() {
        return Err(typhon_common::TyphonError::IoError(std::io::Error::new(std::io::ErrorKind::Other, format!("Search failed for '{}'", query))));
    }
    Ok(())
}
