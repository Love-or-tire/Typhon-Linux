//! Finds the GRUB entry without Plymouth in the ISO, so that the test boots what the menu offers.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{ensure, Context, Result};

use crate::vm::Kernel;

#[derive(Debug, PartialEq)]
struct Entry<'a> {
    kernel: &'a str,
    arguments: &'a str,
    initrd: &'a str,
}

/// Copies kernel and initrd of the entry to `dir`.
pub fn without_plymouth(iso: &Path, dir: &Path) -> Result<Kernel> {
    let config = dir.join("grub.cfg");
    extract(iso, "/boot/grub/grub.cfg", &config)?;
    let text = fs::read_to_string(&config)?;
    let entry = find(&text).context("grub.cfg has no entry with plymouth.enable=0")?;
    let (kernel, initrd) = (dir.join("vmlinuz"), dir.join("initrd"));
    extract(iso, entry.kernel, &kernel)?;
    extract(iso, entry.initrd, &initrd)?;
    Ok(Kernel {
        kernel,
        initrd,
        arguments: entry.arguments.to_owned(),
    })
}

/// The entry that differs from the default only by Plymouth: the one with safe graphics
/// (nomodeset) tests another display driver.
fn find(config: &str) -> Option<Entry<'_>> {
    let mut lines = config.lines().map(str::trim);
    while let Some(line) = lines.next() {
        let Some(command) = line.strip_prefix("linux ") else {
            continue;
        };
        let (kernel, arguments) = command.trim().split_once(' ')?;
        let words: Vec<&str> = arguments.split_whitespace().collect();
        if words.contains(&"plymouth.enable=0") && !words.contains(&"nomodeset") {
            let initrd = lines
                .take_while(|line| *line != "}")
                .find_map(|line| line.strip_prefix("initrd "))?;
            return Some(Entry {
                kernel,
                arguments,
                initrd: initrd.trim(),
            });
        }
    }
    None
}

fn extract(iso: &Path, from: &str, to: &Path) -> Result<()> {
    let output = Command::new("xorriso")
        .args(["-osirrox", "on", "-indev"])
        .arg(iso)
        .args(["-extract", from])
        .arg(to)
        .output()
        .context("run xorriso")?;
    ensure!(
        output.status.success(),
        "extract {from} from {}: {}",
        iso.display(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"
set default=0
menuentry "Typhon" {
    linux /live/vmlinuz boot=live components quiet splash
    initrd /live/initrd
}
menuentry "Safe graphics" {
    linux /live/vmlinuz boot=live components nomodeset quiet plymouth.enable=0
    initrd /live/initrd
}
menuentry "Boot log" {
    linux /live/vmlinuz boot=live components plymouth.enable=0 systemd.show_status=1
    initrd /live/initrd-log
}
"#;

    #[test]
    fn takes_the_entry_without_plymouth_but_with_normal_graphics() {
        assert_eq!(
            find(CONFIG),
            Some(Entry {
                kernel: "/live/vmlinuz",
                arguments: "boot=live components plymouth.enable=0 systemd.show_status=1",
                initrd: "/live/initrd-log",
            })
        );
    }

    #[test]
    fn no_such_entry() {
        assert_eq!(find(&CONFIG.replace("plymouth.enable=0", "quiet")), None);
        assert_eq!(find(""), None);
    }
}
