//! The files the daemon and the D-Bus API share: settings, paired devices, transfer history.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// History lines kept on disk.
const KEEP: usize = 200;

#[derive(Clone)]
pub struct Store {
    pub config: PathBuf,
    pub pairs: PathBuf,
    pub history: PathBuf,
}

/// (phone code, address, unix time of pairing)
pub type Device = (String, String, u64);
/// (unix time, "received" or "sent", file name, bytes)
pub type Entry = (u64, String, String, u64);

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Writes through a private temporary file, so a reader never sees half a file.
fn replace(path: &Path, content: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, content)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    fs::rename(tmp, path)
}

fn read(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

impl Store {
    pub fn at_home(home: &Path) -> Self {
        Self {
            config: home.join(".config/typhon/airdrop-byhand.json"),
            pairs: home.join(".config/typhon/airdrop-pairs.txt"),
            history: home.join(".local/state/typhon/sharebyhand-history.tsv"),
        }
    }

    /// Sets one switch and keeps every other setting. A file that is not a JSON object is left
    /// alone and reported.
    pub fn set_bool(&self, key: &str, value: bool) -> io::Result<()> {
        let text = read(&self.config)?;
        let mut json: serde_json::Value = if text.trim().is_empty() {
            serde_json::json!({})
        } else {
            serde_json::from_str(&text).map_err(io::Error::other)?
        };
        json.as_object_mut()
            .ok_or_else(|| io::Error::other("settings file is not a JSON object"))?
            .insert(key.to_owned(), value.into());
        replace(&self.config, &format!("{json:#}\n"))
    }

    /// One entry per phone, the latest pairing. Pair keys are never returned.
    pub fn devices(&self) -> io::Result<Vec<Device>> {
        let mut devices: Vec<Device> = Vec::new();
        for line in read(&self.pairs)?.lines() {
            let mut fields = line.split('\t').skip(1);
            let (Some(code), Some(ip), Some(time)) = (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            devices.retain(|d| d.0 != code);
            devices.push((code.to_owned(), ip.to_owned(), time.parse().unwrap_or(0)));
        }
        Ok(devices)
    }

    /// Removes every key of a phone and returns how many there were.
    pub fn forget(&self, code: &str) -> io::Result<u32> {
        let text = read(&self.pairs)?;
        let (gone, kept): (Vec<&str>, Vec<&str>) = text
            .lines()
            .partition(|l| l.split('\t').nth(1) == Some(code));
        if !gone.is_empty() {
            let kept: String = kept.iter().map(|l| format!("{l}\n")).collect();
            replace(&self.pairs, &kept)?;
        }
        Ok(gone.len() as u32)
    }

    pub fn record(&self, direction: &str, name: &str, bytes: u64) -> io::Result<()> {
        let name: String = name
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        if let Some(dir) = self.history.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&self.history)?;
        writeln!(file, "{}\t{direction}\t{name}\t{bytes}", now())?;
        let text = read(&self.history)?;
        let lines: Vec<&str> = text.lines().collect();
        if lines.len() > KEEP * 2 {
            let tail: String = lines[lines.len() - KEEP..]
                .iter()
                .map(|l| format!("{l}\n"))
                .collect();
            replace(&self.history, &tail)?;
        }
        Ok(())
    }

    /// Newest first.
    pub fn history(&self, limit: usize) -> io::Result<Vec<Entry>> {
        Ok(read(&self.history)?
            .lines()
            .rev()
            .filter_map(|line| {
                let mut f = line.split('\t');
                Some((
                    f.next()?.parse().ok()?,
                    f.next()?.to_owned(),
                    f.next()?.to_owned(),
                    f.next()?.parse().ok()?,
                ))
            })
            .take(limit.min(KEEP))
            .collect())
    }

    /// Text picked for sharing, kept next to the history until the next one replaces it.
    pub fn write_text(&self, text: &str) -> io::Result<PathBuf> {
        let path = self.history.with_file_name("sharebyhand-text.txt");
        replace(&path, text)?;
        Ok(path)
    }

    pub fn clear_history(&self) -> io::Result<()> {
        replace(&self.history, "")
    }
}
