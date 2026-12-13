//! AppImage files of the current user. They are copied to `~/Applications` and get a menu entry.
//! Nothing here runs as root, and the file is never executed while it is being added.

use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use typhon_common::{Result, TyphonError};
use typhon_dbus::{PackageInfo, PackageSource};

pub const PREFIX: &str = "appimage:";

pub struct AppImages {
    applications: PathBuf,
    menu: PathBuf,
}

/// The part of `id` that names an AppImage: an installed `appimage:name`, or a file to add.
pub fn is_appimage(id: &str) -> bool {
    id.starts_with(PREFIX) || id.to_ascii_lowercase().ends_with(".appimage")
}

fn invalid(message: impl Into<String>) -> TyphonError {
    TyphonError::InvalidArgument(message.into())
}

/// A file-system and menu safe name taken from the file name.
fn slug(file: &Path) -> Result<String> {
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let slug: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches(['.', '-']).to_owned();
    if slug.is_empty() {
        return Err(invalid("the file has no usable name"));
    }
    Ok(slug)
}

fn has_appimage_magic(file: &Path) -> Result<bool> {
    let mut head = [0u8; 11];
    let read = fs::File::open(file)?.read_exact(&mut head);
    Ok(read.is_ok() && head[..4] == *b"\x7fELF" && head[8..10] == *b"AI" && head[10] <= 2)
}

impl AppImages {
    pub fn new(home: &Path) -> Self {
        Self {
            applications: home.join("Applications"),
            menu: home.join(".local/share/applications"),
        }
    }

    pub fn for_current_user() -> Result<Self> {
        let home = std::env::var_os("HOME").ok_or_else(|| invalid("HOME is not set"))?;
        Ok(Self::new(Path::new(&home)))
    }

    fn file(&self, name: &str) -> PathBuf {
        self.applications.join(format!("{name}.AppImage"))
    }

    fn entry(&self, name: &str) -> PathBuf {
        self.menu.join(format!("typhon-appimage-{name}.desktop"))
    }

    /// The path of an installed AppImage given as `appimage:name`.
    pub fn installed(&self, id: &str) -> Result<PathBuf> {
        let name = id.strip_prefix(PREFIX).unwrap_or(id);
        if slug(Path::new(&format!("{name}.AppImage")))? != name {
            return Err(invalid(format!("invalid AppImage name `{name}`")));
        }
        // Only files Typhon added have a menu entry: nothing else in ~/Applications is touched.
        if !self.entry(name).is_file() {
            return Err(invalid(format!("`{name}` was not added by Typhon")));
        }
        Ok(self.file(name))
    }

    pub fn add(&self, source: &Path) -> Result<String> {
        if !has_appimage_magic(source)? {
            return Err(invalid(format!("{} is not an AppImage", source.display())));
        }
        let name = slug(source)?;
        let target = self.file(&name);
        if target.exists() {
            return Err(invalid(format!("{} already exists", target.display())));
        }
        let exec = target
            .to_str()
            .filter(|p| !p.contains(['"', '\\', '`', '$', '%', '\n']))
            .ok_or_else(|| invalid("the home directory path cannot be written in a menu entry"))?;
        fs::create_dir_all(&self.applications)?;
        fs::create_dir_all(&self.menu)?;
        fs::copy(source, &target)?;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
        fs::write(
            self.entry(&name),
            format!(
                "[Desktop Entry]\nType=Application\nName={name}\nExec=\"{exec}\" %U\n\
                 Terminal=false\nCategories=Utility;\nX-Typhon-Source=appimage\n"
            ),
        )?;
        Ok(format!("{PREFIX}{name}"))
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let file = self.installed(id)?;
        let name = id.strip_prefix(PREFIX).unwrap_or(id);
        if file.exists() {
            fs::remove_file(file)?;
        }
        fs::remove_file(self.entry(name))?;
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<PackageInfo>> {
        let entries = match fs::read_dir(&self.menu) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut found: Vec<PackageInfo> = entries
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|f| {
                let name = f
                    .strip_prefix("typhon-appimage-")?
                    .strip_suffix(".desktop")?;
                Some(PackageInfo {
                    id: format!("{PREFIX}{name}"),
                    name: name.to_owned(),
                    version: String::new(),
                    source: PackageSource::AppImage,
                })
            })
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("typhon-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn adds_lists_and_removes() {
        let home = home("appimage");
        let source = home.join("My App.AppImage");
        fs::write(&source, b"\x7fELF\x02\x01\x01\x00AI\x02rest").unwrap();
        let apps = AppImages::new(&home);

        let id = apps.add(&source).unwrap();
        assert_eq!(id, "appimage:My-App");
        assert_eq!(apps.list().unwrap()[0].id, id);
        assert!(apps.add(&source).is_err(), "must not overwrite");
        apps.remove(&id).unwrap();
        assert!(apps.list().unwrap().is_empty());
        assert!(source.exists(), "the original stays");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn refuses_other_files_and_foreign_names() {
        let home = home("appimage-bad");
        let script = home.join("x.AppImage");
        fs::write(&script, b"#!/bin/sh\necho hi\n").unwrap();
        let apps = AppImages::new(&home);
        assert!(apps.add(&script).is_err());

        fs::create_dir_all(home.join("Applications")).unwrap();
        fs::write(home.join("Applications/mine.AppImage"), b"x").unwrap();
        assert!(apps.remove("appimage:mine").is_err());
        assert!(apps.remove("appimage:../x").is_err());
        assert!(home.join("Applications/mine.AppImage").exists());
        fs::remove_dir_all(home).unwrap();
    }
}
