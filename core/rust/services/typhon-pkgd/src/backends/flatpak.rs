//! Flathub through the `flatpak` command, system installation. Arguments are passed directly,
//! never through a shell, and names follow `--`.

use super::Backend;
use async_trait::async_trait;
use tokio::process::Command;
use typhon_common::{Result, TyphonError};
use typhon_dbus::{PackageInfo, PackageRef, PackageSource};

const COLUMNS: &str = "--columns=application,name,version";

pub struct Flatpak;

async fn flatpak(args: &[&str]) -> Result<String> {
    let out = Command::new("flatpak")
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|e| TyphonError::package(format!("cannot run flatpak: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(TyphonError::package(format!("flatpak: {}", err.trim())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Parses tab-separated `application, name, version` rows. Lines without a valid application id,
/// such as "No matches found", are dropped.
fn parse_rows(output: &str) -> Vec<PackageInfo> {
    output
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let app = PackageRef::parse(&format!("flatpak:{}", columns.next()?.trim())).ok()?;
            let name = columns.next().unwrap_or_default().trim();
            Some(PackageInfo {
                id: app.id(),
                name: if name.is_empty() {
                    app.name.clone()
                } else {
                    name.to_owned()
                },
                version: columns.next().unwrap_or_default().trim().to_owned(),
                source: PackageSource::Flatpak,
            })
        })
        .collect()
}

#[async_trait]
impl Backend for Flatpak {
    fn source(&self) -> PackageSource {
        PackageSource::Flatpak
    }

    async fn search(&self, query: &str) -> Result<Vec<PackageInfo>> {
        Ok(parse_rows(
            &flatpak(&["search", "--system", COLUMNS, "--", query]).await?,
        ))
    }

    async fn install(&self, name: &str) -> Result<()> {
        flatpak(&[
            "install",
            "--system",
            "--noninteractive",
            "--",
            "flathub",
            name,
        ])
        .await
        .map(drop)
    }

    async fn remove(&self, name: &str) -> Result<()> {
        flatpak(&["uninstall", "--system", "--noninteractive", "--", name])
            .await
            .map(drop)
    }

    async fn list_installed(&self) -> Result<Vec<PackageInfo>> {
        Ok(parse_rows(
            &flatpak(&["list", "--system", "--app", COLUMNS]).await?,
        ))
    }

    async fn info(&self, name: &str) -> Result<PackageInfo> {
        let id = format!("flatpak:{name}");
        let installed = self.list_installed().await?;
        if let Some(found) = installed.into_iter().find(|p| p.id == id) {
            return Ok(found);
        }
        let found = self.search(name).await?;
        found
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| TyphonError::package(format!("`{name}` not found on Flathub")))
    }

    async fn updates(&self) -> Result<Vec<PackageInfo>> {
        Ok(parse_rows(
            &flatpak(&["remote-ls", "--system", "--updates", COLUMNS]).await?,
        ))
    }

    async fn update_all(&self) -> Result<()> {
        flatpak(&["update", "--system", "--noninteractive"])
            .await
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rows_and_drops_messages() {
        let rows = parse_rows("org.gnome.Calculator\tCalculator\t50.0\nNo matches found\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "flatpak:org.gnome.Calculator");
        assert_eq!(rows[0].version, "50.0");
    }

    #[test]
    fn missing_columns_fall_back() {
        let rows = parse_rows("org.example.App\n");
        assert_eq!(rows[0].name, "org.example.App");
        assert_eq!(rows[0].version, "");
    }
}
