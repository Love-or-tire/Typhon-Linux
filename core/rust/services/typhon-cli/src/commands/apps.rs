use std::process::Command;
use typhon_common::Result;

pub async fn run() -> Result<()> {
    let status = Command::new("typhon-install")
        .status()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to launch typhon-install: {}", e)))?;
    if !status.success() {
        return Err(typhon_common::TyphonError::IoError(std::io::Error::new(std::io::ErrorKind::Other, "typhon-install exited with error")));
    }
    Ok(())
}
