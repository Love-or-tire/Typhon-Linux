//! Reads package versions from snapshot.ubuntu.com to show what a new snapshot changes. This is a
//! report only: during a build apt checks the archive signatures itself.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;

use anyhow::{ensure, Context, Result};
use flate2::read::MultiGzDecoder;

use crate::debver;

/// apt takes nothing from -backports on its own, so it does not decide any version.
const POCKETS: [&str; 3] = ["", "-updates", "-security"];
const COMPONENTS: [&str; 4] = ["main", "restricted", "universe", "multiverse"];

type Versions = BTreeMap<String, String>;

/// Newest version of every amd64 package in `suite` at `snapshot`.
pub fn candidates(suite: &str, snapshot: &str) -> Result<Versions> {
    let mut versions = Versions::new();
    for pocket in POCKETS {
        for component in COMPONENTS {
            let url = format!(
                "https://snapshot.ubuntu.com/ubuntu/{snapshot}/dists/{suite}{pocket}/{component}/binary-amd64/Packages.gz"
            );
            let mut index = String::new();
            MultiGzDecoder::new(download(&url)?.as_slice())
                .read_to_string(&mut index)
                .with_context(|| format!("unpack {url}"))?;
            add_index(&mut versions, &index);
        }
    }
    ensure!(!versions.is_empty(), "no packages in {suite} at {snapshot}");
    Ok(versions)
}

fn add_index(versions: &mut Versions, index: &str) {
    let mut package = "";
    for line in index.lines() {
        if let Some(name) = line.strip_prefix("Package: ") {
            package = name;
        } else if let Some(version) = line.strip_prefix("Version: ") {
            let newer = versions
                .get(package)
                .is_none_or(|known| debver::compare(version, known).is_gt());
            if newer {
                versions.insert(package.to_owned(), version.to_owned());
            }
        }
    }
}

/// One line per package that differs, in the notation of `manifest diff`.
pub fn changes(
    before: &Versions,
    after: &Versions,
    only: Option<&BTreeSet<String>>,
) -> Vec<String> {
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    names
        .into_iter()
        .filter(|name| only.is_none_or(|only| only.contains(*name)))
        .filter_map(|name| match (before.get(name), after.get(name)) {
            (Some(a), Some(b)) if a == b => None,
            (Some(a), Some(b)) => Some(format!("~ {name} {a} -> {b}")),
            (Some(a), None) => Some(format!("- {name} {a}")),
            (None, Some(b)) => Some(format!("+ {name} {b}")),
            (None, None) => None,
        })
        .collect()
}

/// Package names from a manifest or from core/build/packages/*.list.
pub fn read_names(path: &Path) -> Result<BTreeSet<String>> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    Ok(parse_names(&text))
}

fn parse_names(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|line| line.split('#').next()?.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

/// curl, as in the build scripts: no TLS stack in this tool.
pub fn download(url: &str) -> Result<Vec<u8>> {
    output(Command::new("curl").args(["-fsSL", "--retry", "3", "--", url]))
        .with_context(|| format!("download {url}"))
}

/// Today at 00:00 UTC, as a snapshot name.
pub fn today() -> Result<String> {
    let stdout = output(Command::new("date").args(["-u", "+%Y%m%dT000000Z"]))?;
    Ok(String::from_utf8(stdout)?.trim().to_owned())
}

fn output(command: &mut Command) -> Result<Vec<u8>> {
    let result = command
        .output()
        .with_context(|| format!("run {}", command.get_program().to_string_lossy()))?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    Ok(result.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_version() {
        let mut versions = Versions::new();
        add_index(
            &mut versions,
            "Package: bash\nArchitecture: amd64\nVersion: 5.3-1\n\nPackage: vim\nVersion: 2:9.1\n",
        );
        add_index(&mut versions, "Package: bash\nVersion: 5.3-1ubuntu0.1\n");
        add_index(&mut versions, "Package: bash\nVersion: 5.2-9\n");
        assert_eq!(versions["bash"], "5.3-1ubuntu0.1");
        assert_eq!(versions["vim"], "2:9.1");
    }

    #[test]
    fn lists_changes_for_the_wanted_packages() {
        let versions = |items: &[(&str, &str)]| -> Versions {
            items
                .iter()
                .map(|(name, version)| (name.to_string(), version.to_string()))
                .collect()
        };
        let before = versions(&[("bash", "1"), ("curl", "1"), ("old", "1"), ("same", "1")]);
        let after = versions(&[("bash", "2"), ("curl", "2"), ("new", "1"), ("same", "1")]);
        assert_eq!(
            changes(&before, &after, None),
            ["~ bash 1 -> 2", "~ curl 1 -> 2", "+ new 1", "- old 1"]
        );
        let only = parse_names("# list\nbash # shell\n\nsame\t1\n");
        assert_eq!(changes(&before, &after, Some(&only)), ["~ bash 1 -> 2"]);
    }
}
