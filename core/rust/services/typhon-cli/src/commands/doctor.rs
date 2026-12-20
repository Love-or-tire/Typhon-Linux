use std::process::Command;
use typhon_common::Result;

pub async fn run() -> Result<()> {
    let status = Command::new("typhon-help")
        .arg("--check")
        .status()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to run typhon-help --check: {}", e)))?;
    if !status.success() {
        return Err(typhon_common::TyphonError::IoError(std::io::Error::new(std::io::ErrorKind::Other, "typhon-help --check failed")));
    }
    Ok(())
}
