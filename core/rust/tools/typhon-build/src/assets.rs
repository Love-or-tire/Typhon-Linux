//! Image files that are not in git, pinned in core/build/assets.sha256 (sha256sum format, so
//! typhon-build.sh can check them with `sha256sum -c`).

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};

pub const LIST: &str = "assets.sha256";
/// Directories under core/build that the list covers completely.
const DIRS: [&str; 2] = ["assets", "plymouth"];

#[derive(Debug, PartialEq)]
pub struct Asset {
    sha256: String,
    /// Relative to core/build, with `/`.
    path: String,
}

impl Asset {
    /// Release files have no directories, so the path becomes part of the name.
    fn release_name(&self) -> String {
        self.path.replace('/', "__")
    }
}

pub fn load(list: &Path) -> Result<Vec<Asset>> {
    let text = fs::read_to_string(list).with_context(|| format!("read {}", list.display()))?;
    parse(&text).with_context(|| format!("{}", list.display()))
}

fn parse(text: &str) -> Result<Vec<Asset>> {
    let assets = text
        .lines()
        .map(|line| {
            let (sha256, path) = line
                .split_once("  ")
                .with_context(|| format!("not a sha256sum line: {line:?}"))?;
            ensure!(
                sha256.len() == 64
                    && sha256
                        .bytes()
                        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "not a SHA-256: {sha256:?}"
            );
            // The path is written to on fetch: keep it inside the listed directories.
            let parts: Vec<Component> = Path::new(path).components().collect();
            let inside = parts
                .iter()
                .all(|part| matches!(part, Component::Normal(_)))
                && parts.len() > 1
                && DIRS.iter().any(|dir| parts[0].as_os_str() == *dir);
            ensure!(inside, "path outside {}: {path:?}", DIRS.join("/, "));
            Ok(Asset {
                sha256: sha256.to_owned(),
                path: path.to_owned(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(!assets.is_empty(), "the list is empty");
    Ok(assets)
}

/// Every missing, changed or unlisted file.
pub fn verify(build_dir: &Path, assets: &[Asset]) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    for asset in assets {
        let file = build_dir.join(&asset.path);
        if !file.is_file() {
            problems.push(format!("{}: missing", asset.path));
        } else if hash_file(&file)? != asset.sha256 {
            problems.push(format!(
                "{}: differs from {LIST}; if the change is meant, run `typhon-build assets lock`",
                asset.path
            ));
        }
    }
    for path in files(build_dir)? {
        if !assets.iter().any(|asset| asset.path == path) {
            problems.push(format!("{path}: not in {LIST}"));
        }
    }
    Ok(problems)
}

pub fn write_list(build_dir: &Path, list: &Path) -> Result<usize> {
    let paths = files(build_dir)?;
    ensure!(!paths.is_empty(), "no files in {}", DIRS.join(", "));
    let mut text = String::new();
    for path in &paths {
        text += &format!("{}  {path}\n", hash_file(&build_dir.join(path))?);
    }
    parse(&text)?;
    fs::write(list, text).with_context(|| format!("write {}", list.display()))?;
    Ok(paths.len())
}

pub fn export(build_dir: &Path, assets: &[Asset], dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    for asset in assets {
        fs::copy(build_dir.join(&asset.path), dir.join(asset.release_name()))
            .with_context(|| format!("copy {}", asset.path))?;
    }
    Ok(())
}

/// Downloads the missing files. A file that is there but differs is someone's work: it is
/// reported, never replaced.
pub fn fetch(build_dir: &Path, assets: &[Asset], base_url: &str) -> Result<()> {
    for asset in assets {
        let file = build_dir.join(&asset.path);
        if file.exists() {
            continue;
        }
        let url = format!(
            "{}/{}",
            base_url.trim_end_matches('/'),
            asset.release_name()
        );
        let data = crate::archive::download(&url)?;
        let actual = hash(&data);
        if actual != asset.sha256 {
            bail!("{url}: SHA-256 is {actual}, {LIST} says {}", asset.sha256);
        }
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&file, data).with_context(|| format!("write {}", file.display()))?;
        println!("fetched {}", asset.path);
    }
    let problems = verify(build_dir, assets)?;
    ensure!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// Sorted paths, relative to `build_dir`, of the files in the pinned directories.
fn files(build_dir: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut pending: Vec<PathBuf> = DIRS.iter().map(PathBuf::from).collect();
    while let Some(dir) = pending.pop() {
        let full = build_dir.join(&dir);
        if !full.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&full).with_context(|| format!("read {}", full.display()))? {
            let entry = entry?;
            let path = dir.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                pending.push(path);
            } else {
                let name = path.to_str().context("file name is not UTF-8")?;
                found.push(name.to_owned());
            }
        }
    }
    found.sort();
    Ok(found)
}

fn hash_file(path: &Path) -> Result<String> {
    Ok(hash(
        &fs::read(path).with_context(|| format!("read {}", path.display()))?,
    ))
}

fn hash(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn build_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("assets")).unwrap();
        fs::create_dir_all(dir.path().join("plymouth/boot")).unwrap();
        fs::write(dir.path().join("assets/logo.png"), "abc").unwrap();
        fs::write(dir.path().join("plymouth/boot/a.script"), "abc").unwrap();
        dir
    }

    #[test]
    fn lock_then_verify() {
        let dir = build_dir();
        let list = dir.path().join(LIST);
        assert_eq!(write_list(dir.path(), &list).unwrap(), 2);
        assert_eq!(
            fs::read_to_string(&list).unwrap(),
            format!("{ABC}  assets/logo.png\n{ABC}  plymouth/boot/a.script\n")
        );
        let assets = load(&list).unwrap();
        assert!(verify(dir.path(), &assets).unwrap().is_empty());

        fs::write(dir.path().join("assets/logo.png"), "new logo").unwrap();
        fs::remove_file(dir.path().join("plymouth/boot/a.script")).unwrap();
        fs::write(dir.path().join("plymouth/boot/b.png"), "x").unwrap();
        let problems = verify(dir.path(), &assets).unwrap();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].starts_with("assets/logo.png: differs"));
        assert_eq!(problems[1], "plymouth/boot/a.script: missing");
        assert!(problems[2].starts_with("plymouth/boot/b.png: not in"));
    }

    #[test]
    fn export_uses_flat_names() {
        let dir = build_dir();
        let list = dir.path().join(LIST);
        write_list(dir.path(), &list).unwrap();
        let out = dir.path().join("out");
        export(dir.path(), &load(&list).unwrap(), &out).unwrap();
        assert!(out.join("assets__logo.png").is_file());
        assert!(out.join("plymouth__boot__a.script").is_file());
    }

    #[test]
    fn fetch_restores_missing_files_and_checks_the_hash() {
        let dir = build_dir();
        let list = dir.path().join(LIST);
        write_list(dir.path(), &list).unwrap();
        let assets = load(&list).unwrap();
        let release = dir.path().join("release");
        export(dir.path(), &assets, &release).unwrap();
        let url = format!("file://{}", release.display());

        fs::remove_dir_all(dir.path().join("plymouth")).unwrap();
        fetch(dir.path(), &assets, &url).unwrap();
        assert!(verify(dir.path(), &assets).unwrap().is_empty());

        fs::remove_file(dir.path().join("assets/logo.png")).unwrap();
        fs::write(release.join("assets__logo.png"), "tampered").unwrap();
        assert!(fetch(dir.path(), &assets, &url).is_err());
        assert!(!dir.path().join("assets/logo.png").exists());
    }

    #[test]
    fn fetch_never_replaces_a_changed_file() {
        let dir = build_dir();
        let list = dir.path().join(LIST);
        write_list(dir.path(), &list).unwrap();
        let assets = load(&list).unwrap();
        fs::write(dir.path().join("assets/logo.png"), "new logo").unwrap();
        assert!(fetch(dir.path(), &assets, "file:///nonexistent").is_err());
        assert_eq!(
            fs::read_to_string(dir.path().join("assets/logo.png")).unwrap(),
            "new logo"
        );
    }

    #[test]
    fn rejects_bad_lists() {
        for line in [
            String::new(),
            "abc  assets/logo.png".to_owned(),
            format!("{ABC}  assets/../../etc/passwd"),
            format!("{ABC}  /etc/passwd"),
            format!("{ABC}  scripts/typhon-build.sh"),
            format!("{ABC}  assets"),
        ] {
            assert!(parse(&line).is_err(), "accepted {line:?}");
        }
    }
}
