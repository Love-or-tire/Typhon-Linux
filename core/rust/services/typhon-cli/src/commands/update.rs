use std::process::Command;
use typhon_common::Result;

pub async fn run() -> Result<()> {
    let status = Command::new("sudo")
        .args(["apt-get", "update"])
        .status()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to run apt-get update: {}", e)))?;
    if !status.success() {
        return Err(typhon_common::TyphonError::IoError(std::io::Error::new(std::io::ErrorKind::Other, "apt-get update failed")));
    }
    let status = Command::new("sudo")
        .args(["apt-get", "upgrade", "-y"])
        .status()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to run apt-get upgrade: {}", e)))?;
    if !status.success() {
        return Err(typhon_common::TyphonError::IoError(std::io::Error::new(std::io::ErrorKind::Other, "apt-get upgrade failed")));
    }
    Ok(())
}
