use std::process::Command;
use typhon_common::Result;

pub async fn run(action: String) -> Result<()> {
    let mut cmd = Command::new("typhon-help");
    cmd.arg("--auto");
    if action != "full-auto" {
        cmd.arg("--action").arg(action);
    }
    let status = cmd
        .status()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to run typhon-help --auto: {}", e)))?;
    if !status.success() {
        return Err(typhon_common::TyphonError::IoError(std::io::Error::new(std::io::ErrorKind::Other, "typhon-help --auto failed")));
    }
    Ok(())
}
