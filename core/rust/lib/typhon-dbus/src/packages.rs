use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

/// Package information
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct PackageInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub source: PackageSource,
}

/// Package source/backend
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type, PartialEq, Eq)]
pub enum PackageSource {
    Flatpak,
    Apt,
    AppImage,
    Android,
    Windows,
    Snap,
}

/// Client side of the package management interface served by `typhon-pkgd`.
#[zbus::proxy(
    interface = "io.typhon.Packages1",
    default_service = "io.typhon.Packages1",
    default_path = "/io/typhon/Packages1"
)]
pub trait Packages {
    /// Search for packages
    fn search(&self, query: &str) -> zbus::Result<Vec<PackageInfo>>;

    /// Install a package
    fn install(&self, id: &str) -> zbus::Result<()>;

    /// Remove a package
    fn remove(&self, id: &str) -> zbus::Result<()>;

    /// Get package information
    fn get_info(&self, id: &str) -> zbus::Result<PackageInfo>;

    /// List installed packages
    fn list_installed(&self) -> zbus::Result<Vec<PackageInfo>>;

    /// Refreshes the package lists and returns what has a newer version.
    fn list_updates(&self) -> zbus::Result<Vec<PackageInfo>>;

    /// Installs all updates.
    fn update_all(&self) -> zbus::Result<()>;
}

/// A package name together with the backend that owns it, written `source:name`.
///
/// Every id that reaches a backend goes through [`PackageRef::parse`], so a name can never be
/// read as a command-line option or as a path (SEC4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRef {
    pub source: PackageSource,
    pub name: String,
}

impl PackageRef {
    /// Parses `flatpak:org.gnome.Calculator`, `apt:htop`, or a bare name. A bare name with two or
    /// more dots and an upper-case letter or three parts is taken as a Flatpak application id.
    pub fn parse(id: &str) -> Result<Self, String> {
        let (source, name) = match id.split_once(':') {
            Some(("flatpak", name)) => (PackageSource::Flatpak, name),
            Some(("apt", name)) => (PackageSource::Apt, name),
            Some((other, _)) => return Err(format!("unknown package source `{other}`")),
            None if is_flatpak_id(id) => (PackageSource::Flatpak, id),
            None => (PackageSource::Apt, id),
        };
        let valid = match source {
            PackageSource::Flatpak => is_flatpak_id(name),
            _ => is_apt_name(name),
        };
        if !valid {
            return Err(format!("invalid package name `{name}`"));
        }
        Ok(Self {
            source,
            name: name.to_owned(),
        })
    }

    pub fn id(&self) -> String {
        let prefix = match self.source {
            PackageSource::Flatpak => "flatpak",
            PackageSource::Apt => "apt",
            PackageSource::AppImage => "appimage",
            PackageSource::Android => "android",
            PackageSource::Windows => "windows",
            PackageSource::Snap => "snap",
        };
        format!("{prefix}:{}", self.name)
    }
}

/// Debian package name: starts with a letter or digit, then `a-z 0-9 + . -`.
fn is_apt_name(name: &str) -> bool {
    name.len() >= 2
        && name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && !name.ends_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+.-".contains(c))
}

/// Flatpak application id: at least three dot-separated parts of `A-Z a-z 0-9 _ -`.
fn is_flatpak_id(name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    name.len() <= 255
        && parts.len() >= 3
        && parts.iter().all(|p| {
            p.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prefixed_and_bare_names() {
        let calc = PackageRef::parse("org.gnome.Calculator").unwrap();
        assert_eq!(calc.source, PackageSource::Flatpak);
        assert_eq!(calc.id(), "flatpak:org.gnome.Calculator");
        assert_eq!(PackageRef::parse("htop").unwrap().id(), "apt:htop");
        assert_eq!(PackageRef::parse("apt:g++").unwrap().name, "g++");
        assert_eq!(
            PackageRef::parse("python3.13").unwrap().source,
            PackageSource::Apt
        );
    }

    #[test]
    fn rejects_options_paths_and_unknown_sources() {
        for bad in [
            "",
            "-y",
            "apt:--purge",
            "apt:htop-",
            "apt:../etc",
            "a b",
            "flatpak:--system",
            "flatpak:org.example",
            "snap:firefox",
            "apt:htop;rm",
        ] {
            assert!(PackageRef::parse(bad).is_err(), "accepted {bad:?}");
        }
    }
}
