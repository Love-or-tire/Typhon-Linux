//! Every change is written to a journal before it is made, so `undo` can put it back.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub struct Journal {
    /// `/` on a real machine; a scratch directory in tests.
    pub root: PathBuf,
    pub backup: PathBuf,
}

impl Journal {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            backup: root.join("var/backups/typhon-rebrand"),
        }
    }

    pub fn live(&self) -> bool {
        self.root == Path::new("/")
    }

    /// `/etc/x` as a path under the root.
    pub fn path(&self, absolute: &str) -> PathBuf {
        self.root.join(absolute.trim_start_matches('/'))
    }

    pub fn record(&self, fields: &[&str]) -> io::Result<()> {
        fs::create_dir_all(&self.backup)?;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.backup.join("journal"))?;
        writeln!(file, "{}", fields.join("\t"))
    }

    pub fn entries(&self) -> io::Result<Vec<Vec<String>>> {
        match fs::read_to_string(self.backup.join("journal")) {
            Ok(text) => Ok(text
                .lines()
                .map(|l| l.split('\t').map(str::to_owned).collect())
                .collect()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// Writes a file, keeping the first original. Returns false if it already had this content.
    pub fn write(&self, absolute: &str, content: &[u8]) -> io::Result<bool> {
        let target = self.path(absolute);
        match fs::read(&target) {
            Ok(old) if old == content => return Ok(false),
            Ok(_) => {
                let saved = self
                    .backup
                    .join("files")
                    .join(absolute.trim_start_matches('/'));
                if !saved.exists() && !self.has("new", absolute)? {
                    fs::create_dir_all(saved.parent().expect("has a parent"))?;
                    fs::copy(&target, &saved)?;
                    self.record(&["file", absolute])?;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !self.has("new", absolute)? {
                    self.record(&["new", absolute])?;
                }
                fs::create_dir_all(target.parent().expect("has a parent"))?;
            }
            Err(e) => return Err(e),
        }
        fs::write(&target, content)?;
        Ok(true)
    }

    fn has(&self, kind: &str, value: &str) -> io::Result<bool> {
        Ok(self
            .entries()?
            .iter()
            .any(|e| e.len() > 1 && e[0] == kind && e[1] == value))
    }

    pub fn set_mode(&self, absolute: &str, mode: u32) -> io::Result<()> {
        let target = self.path(absolute);
        let Ok(meta) = fs::metadata(&target) else {
            return Ok(());
        };
        let old = meta.permissions().mode() & 0o7777;
        if old != mode {
            self.record(&["mode", absolute, &format!("{old:o}")])?;
            fs::set_permissions(&target, fs::Permissions::from_mode(mode))?;
        }
        Ok(())
    }

    /// Restores one `file`, `new` or `mode` entry.
    pub fn restore(&self, entry: &[String]) -> io::Result<()> {
        match entry {
            [kind, path] if kind == "file" => {
                let saved = self.backup.join("files").join(path.trim_start_matches('/'));
                fs::copy(&saved, self.path(path))?;
                fs::remove_file(saved)
            }
            [kind, path] if kind == "new" => match fs::remove_file(self.path(path)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            [kind, path, mode] if kind == "mode" => {
                let mode = u32::from_str_radix(mode, 8).map_err(io::Error::other)?;
                fs::set_permissions(self.path(path), fs::Permissions::from_mode(mode))
            }
            _ => Ok(()),
        }
    }
}
