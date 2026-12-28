use std::process::Command;
use typhon_common::Result;

pub async fn run(package: String) -> Result<()> {
    let status = Command::new("sudo")
        .args(["apt-get", "remove", "-y", "--", super::package_name(&package)?])
        .status()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to run apt-get remove: {}", e)))?;
    if !status.success() {
        return Err(typhon_common::TyphonError::IoError(std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to remove '{}'", package))));
    }
    Ok(())
}
