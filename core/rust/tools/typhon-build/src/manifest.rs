//! filesystem.manifest: one `package<TAB>version` line per installed package.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;

use anyhow::{ensure, Context, Result};

/// Versions by package. A package has several when it is installed for several architectures.
pub type Manifest = BTreeMap<String, BTreeSet<String>>;

pub fn load(path: &Path) -> Result<Manifest> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    parse(&text).with_context(|| format!("{}", path.display()))
}

fn parse(text: &str) -> Result<Manifest> {
    let mut manifest = Manifest::new();
    for (number, line) in text.lines().enumerate() {
        let (package, version) = line
            .split_once('\t')
            .filter(|(package, version)| !package.is_empty() && !version.is_empty())
            .with_context(|| format!("line {}: not `package<TAB>version`", number + 1))?;
        manifest
            .entry(package.to_owned())
            .or_default()
            .insert(version.to_owned());
    }
    // Two failed builds must not count as two equal builds.
    ensure!(!manifest.is_empty(), "the manifest is empty");
    Ok(manifest)
}

#[derive(Debug, Default, PartialEq)]
pub struct Diff {
    packages: usize,
    different: Vec<String>,
    floating: Vec<String>,
}

impl Diff {
    pub fn is_same(&self) -> bool {
        self.different.is_empty()
    }
}

/// Compares two manifests. A package in `floating` may change its version, but it must still be
/// in both: a build that lost Chrome to a network error is not the same build.
pub fn diff(old: &Manifest, new: &Manifest, floating: &[String]) -> Diff {
    let join = |versions: &BTreeSet<String>| {
        versions
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    let mut result = Diff {
        packages: names.len(),
        ..Diff::default()
    };
    for name in names {
        match (old.get(name), new.get(name)) {
            (Some(a), Some(b)) if a == b => {}
            (Some(a), Some(b)) => {
                let line = format!("~ {name} {} -> {}", join(a), join(b));
                if floating.contains(name) {
                    result.floating.push(line);
                } else {
                    result.different.push(line);
                }
            }
            (Some(a), None) => result.different.push(format!("- {name} {}", join(a))),
            (None, Some(b)) => result.different.push(format!("+ {name} {}", join(b))),
            (None, None) => unreachable!("every name comes from one of the manifests"),
        }
    }
    result
}

impl fmt::Display for Diff {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for line in &self.different {
            writeln!(f, "{line}")?;
        }
        for line in &self.floating {
            writeln!(f, "{line} (allowed by build.lock)")?;
        }
        if self.is_same() {
            writeln!(f, "SAME: {} packages", self.packages)
        } else {
            writeln!(
                f,
                "DIFFERENT: {} of {} packages",
                self.different.len(),
                self.packages
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(text: &str) -> Manifest {
        parse(text).unwrap()
    }

    #[test]
    fn same_manifests() {
        let a = manifest("bash\t5.3\nlibc6\t2.42\n");
        let result = diff(&a, &a, &[]);
        assert!(result.is_same());
        assert_eq!(result.to_string(), "SAME: 2 packages\n");
    }

    #[test]
    fn reports_added_removed_and_changed() {
        let old = manifest("bash\t5.3\ncurl\t8\nvim\t9\n");
        let new = manifest("bash\t5.4\ncurl\t8\nzsh\t5\n");
        let result = diff(&old, &new, &[]);
        assert!(!result.is_same());
        assert_eq!(
            result.different,
            ["~ bash 5.3 -> 5.4", "- vim 9", "+ zsh 5"]
        );
    }

    #[test]
    fn floating_package_may_change_version_but_not_vanish() {
        let floating = ["google-chrome-stable".to_owned()];
        let old = manifest("bash\t5.3\ngoogle-chrome-stable\t150\n");
        let new = manifest("bash\t5.3\ngoogle-chrome-stable\t151\n");
        let result = diff(&old, &new, &floating);
        assert!(result.is_same());
        assert_eq!(result.floating.len(), 1);
        assert!(!diff(&old, &manifest("bash\t5.3\n"), &floating).is_same());
    }

    #[test]
    fn rejects_empty_and_broken_manifests() {
        for text in ["", "bash 5.3\n", "bash\t\n", "bash\t5.3\n\n"] {
            assert!(parse(text).is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn keeps_every_architecture() {
        let both = manifest("libc6\t2.42\nlibc6\t2.43\n");
        assert!(!diff(&both, &manifest("libc6\t2.43\n"), &[]).is_same());
    }
}
