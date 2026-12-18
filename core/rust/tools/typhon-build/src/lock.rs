//! core/build/build.lock and the other pins that live where their tools read them.

use std::fs;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

/// Workflows whose job containers decide what goes into the ISO.
const PINNED_WORKFLOWS: [&str; 2] = [
    ".github/workflows/build-iso.yml",
    ".github/workflows/typhon-desktop.yml",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    pub suite: String,
    pub snapshot: String,
    #[serde(default)]
    pub assets: AssetsPin,
    #[serde(default)]
    pub manifest: ManifestRules,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetsPin {
    pub base_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestRules {
    /// Packages whose version may differ between two builds.
    #[serde(default)]
    pub floating: Vec<String>,
}

impl Lock {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("{}", path.display()))
    }

    fn parse(text: &str) -> Result<Self> {
        let lock: Self = toml::from_str(text)?;
        ensure!(
            !lock.suite.is_empty() && lock.suite.bytes().all(|b| b.is_ascii_lowercase()),
            "suite {:?} is not a Debian codename",
            lock.suite
        );
        validate_snapshot(&lock.snapshot)?;
        for (key, value) in [("suite", &lock.suite), ("snapshot", &lock.snapshot)] {
            ensure!(
                shell_value(text, key) == Some(value.as_str()),
                "{key} must be one plain `{key} = \"value\"` line, typhon-build.sh reads it with sed"
            );
        }
        if let Some(url) = &lock.assets.base_url {
            ensure!(
                url.starts_with("https://"),
                "assets.base_url must use https: {url}"
            );
        }
        Ok(lock)
    }
}

/// What the sed expression in typhon-build.sh gets for `key`.
fn shell_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut values = text.lines().filter_map(|line| {
        line.strip_prefix(key)?
            .strip_prefix(" = \"")?
            .strip_suffix('"')
    });
    let value = values.next()?;
    values.next().is_none().then_some(value)
}

/// Accepts YYYYMMDDTHHMMSSZ, the form snapshot.debian.org uses in its URLs.
pub fn validate_snapshot(snapshot: &str) -> Result<()> {
    let bytes = snapshot.as_bytes();
    let shape = bytes.len() == 16
        && bytes.iter().enumerate().all(|(i, b)| match i {
            8 => *b == b'T',
            15 => *b == b'Z',
            _ => b.is_ascii_digit(),
        });
    ensure!(
        shape,
        "snapshot {snapshot:?} is not of the form 20261212T000000Z"
    );
    let number = |from: usize, to: usize| snapshot[from..to].parse::<u32>().unwrap_or(u32::MAX);
    ensure!(
        (1..=12).contains(&number(4, 6))
            && (1..=31).contains(&number(6, 8))
            && number(9, 11) < 24
            && number(11, 13) < 60
            && number(13, 15) < 60,
        "snapshot {snapshot:?} is not a valid date and time"
    );
    Ok(())
}

/// Replaces the snapshot line and leaves the comments and the other values alone.
pub fn write_snapshot(path: &Path, snapshot: &str) -> Result<()> {
    let text = fs::read_to_string(path)?;
    let updated = replace_snapshot(&text, snapshot);
    Lock::parse(&updated)?;
    fs::write(path, updated).with_context(|| format!("write {}", path.display()))
}

fn replace_snapshot(text: &str, snapshot: &str) -> String {
    text.lines()
        .map(|line| {
            if line.starts_with("snapshot = ") {
                format!("snapshot = \"{snapshot}\"\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect()
}

/// Pins outside build.lock: the Rust toolchain, the CI images and the list of assets.
pub fn check_repo(root: &Path) -> Result<Vec<String>> {
    let read = |path: &str| {
        fs::read_to_string(root.join(path))
            .with_context(|| format!("read {}", root.join(path).display()))
    };
    let mut problems = Vec::new();

    let toolchain = "core/rust/rust-toolchain.toml";
    if let Err(error) = check_toolchain(&read(toolchain)?) {
        problems.push(format!("{toolchain}: {error:#}"));
    }
    for workflow in PINNED_WORKFLOWS {
        for image in unpinned_images(&read(workflow)?) {
            problems.push(format!("{workflow}: image {image} has no sha256 digest"));
        }
    }
    crate::assets::load(&root.join("core/build").join(crate::assets::LIST))?;
    Ok(problems)
}

fn check_toolchain(text: &str) -> Result<()> {
    #[derive(Deserialize)]
    struct File {
        toolchain: Toolchain,
    }
    #[derive(Deserialize)]
    struct Toolchain {
        channel: String,
    }
    let channel = toml::from_str::<File>(text)?.toolchain.channel;
    let parts: Vec<&str> = channel.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|part| part.parse::<u32>().is_err()) {
        bail!("channel {channel:?} is not an exact version such as 1.93.1");
    }
    Ok(())
}

/// Images of `container: <image>` lines, and of the `image: <image>` lines below a bare
/// `container:`, that name no digest.
fn unpinned_images(workflow: &str) -> Vec<&str> {
    workflow
        .lines()
        .map(str::trim)
        .filter_map(|line| {
            line.strip_prefix("container:")
                .or_else(|| line.strip_prefix("image:"))
        })
        .map(|image| image.split(" #").next().unwrap_or_default().trim())
        .filter(|image| !image.is_empty() && !image.contains("@sha256:"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "# note\nsuite = \"forky\"\nsnapshot = \"20261212T000000Z\"\n\n[manifest]\nfloating = [\"google-chrome-stable\"]\n";

    fn repo_root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.."))
    }

    #[test]
    fn the_repository_is_pinned() {
        Lock::load(&repo_root().join("core/build/build.lock")).unwrap();
        assert_eq!(check_repo(repo_root()).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn parses_a_lock() {
        let lock = Lock::parse(GOOD).unwrap();
        assert_eq!(lock.suite, "forky");
        assert_eq!(lock.manifest.floating, ["google-chrome-stable"]);
        assert!(lock.assets.base_url.is_none());
    }

    #[test]
    fn rejects_bad_locks() {
        for (from, to) in [
            ("forky", "Forky; rm"),
            ("20261212T000000Z", "latest"),
            ("20261212T000000Z", "20261312T000000Z"),
            ("20261212T000000Z", "20261212T250000Z"),
            ("suite = ", "suite  =  "),
            ("[manifest]", "[manifset]"),
            (
                "[manifest]",
                "[assets]\nbase_url = \"http://x\"\n[manifest]",
            ),
        ] {
            let text = GOOD.replace(from, to);
            assert!(Lock::parse(&text).is_err(), "accepted: {text}");
        }
    }

    #[test]
    fn update_changes_only_the_snapshot() {
        let updated = replace_snapshot(GOOD, "20270101T000000Z");
        assert_eq!(updated, GOOD.replace("20261212T", "20270101T"));
    }

    #[test]
    fn toolchain_must_be_exact() {
        let file = |channel: &str| format!("[toolchain]\nchannel = \"{channel}\"\n");
        assert!(check_toolchain(&file("1.93.1")).is_ok());
        for channel in ["stable", "1.93", "nightly-2026-12-01", "1.93.x"] {
            assert!(check_toolchain(&file(channel)).is_err(), "{channel}");
        }
    }

    #[test]
    fn finds_images_without_a_digest() {
        let workflow = "jobs:\n  a:\n    container: debian:forky\n  b:\n    container: debian:forky@sha256:f367 # note\n  c:\n    container:\n      image: debian:sid\n";
        assert_eq!(unpinned_images(workflow), ["debian:forky", "debian:sid"]);
    }
}
