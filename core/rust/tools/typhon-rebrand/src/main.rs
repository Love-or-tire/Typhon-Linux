//! Re-brands an installed machine as Typhon and takes Ubuntu's own tools off it.
//!
//! `sudo typhon-rebrand apply [--deb typhon-pkgd.deb]` and `sudo typhon-rebrand undo`.
//! See docs/REBRAND.md for what it does and what it leaves alone.

mod journal;
mod packages;

use journal::Journal;
use packages::{installed, output};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const LOGO_LIGHT: &str = "/usr/share/pixmaps/ubuntu-logo-text.svg";
const LOGO_DARK: &str = "/usr/share/pixmaps/ubuntu-logo-text-dark.svg";

/// Login-screen and MOTD scripts that advertise Ubuntu services.
const MOTD: &[&str] = &[
    "10-help-text",
    "50-motd-news",
    "91-contract-ua-esm-status",
    "91-release-upgrade",
    "95-hwe-eol",
];

fn wordmark(colour: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"176\" height=\"48\">\
         <text x=\"88\" y=\"36\" font-family=\"sans-serif\" font-size=\"36\" font-weight=\"bold\" \
         text-anchor=\"middle\" fill=\"{colour}\">Typhon</text></svg>\n"
    )
}

/// Replaces `KEY=…` lines; other lines stay.
fn set_keys(text: &str, keys: &[(&str, &str)]) -> String {
    text.lines()
        .map(|line| {
            keys.iter()
                .find(|(k, _)| line.split_once('=').is_some_and(|(found, _)| found == *k))
                .map_or_else(|| line.to_owned(), |(k, v)| format!("{k}={v}"))
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// A copy of a menu entry with extra actions, each a `typhon` command in a terminal.
fn with_actions(entry: &str, actions: &[(&str, &str, &str)]) -> String {
    let ids: String = actions.iter().map(|(id, _, _)| format!("{id};")).collect();
    let mut out = String::new();
    for line in entry.lines().filter(|l| !l.starts_with("Actions=")) {
        out.push_str(line);
        out.push('\n');
        if line == "[Desktop Entry]" {
            out.push_str(&format!("Actions={ids}\n"));
        }
    }
    for (id, name, args) in actions {
        out.push_str(&format!(
            "\n[Desktop Action {id}]\nName={name}\nExec=ptyxis --new-window -- /usr/bin/typhon {args} --wait\n"
        ));
    }
    out
}

const ACTIONS: &[(&str, &str, &str)] = &[
    ("typhon-doctor", "Kiểm tra sức khỏe máy", "doctor"),
    ("typhon-fix-network", "Sửa mạng", "fix network"),
    ("typhon-fix-packages", "Sửa gói cài dở", "fix packages"),
    ("typhon-fix-all", "Sửa toàn bộ", "fix full-auto"),
];

/// Branding that only edits files.
fn brand_files(j: &Journal) -> io::Result<()> {
    if let Ok(text) = fs::read_to_string(j.path("/etc/lsb-release")) {
        let text = set_keys(
            &text,
            &[
                ("DISTRIB_ID", "Typhon"),
                ("DISTRIB_DESCRIPTION", "\"Typhon 1.0.0\""),
            ],
        );
        j.write("/etc/lsb-release", text.as_bytes())?;
    }
    // Same file name, so the saved login session still matches; only the shown name changes.
    if let Ok(text) = fs::read_to_string(j.path("/usr/share/wayland-sessions/ubuntu.desktop")) {
        let text = set_keys(
            &text,
            &[
                ("Name", "Typhon"),
                ("Comment", "This session logs you into Typhon"),
            ],
        );
        j.write(
            "/usr/local/share/wayland-sessions/ubuntu.desktop",
            text.as_bytes(),
        )?;
    }
    for (logo, colour) in [(LOGO_LIGHT, "#2e3436"), (LOGO_DARK, "#ffffff")] {
        if j.path(logo).exists() {
            j.write(logo, wordmark(colour).as_bytes())?;
        }
    }
    for script in MOTD {
        j.set_mode(&format!("/etc/update-motd.d/{script}"), 0o644)?;
    }
    Ok(())
}

/// Moves TyHelp's repairs into Help and Settings, then hides the old launchers.
fn menu_entries(j: &Journal, user_apps: Option<&Path>) -> io::Result<()> {
    for app in ["org.gnome.Yelp.desktop", "org.gnome.Settings.desktop"] {
        if let Ok(entry) = fs::read_to_string(j.path(&format!("/usr/share/applications/{app}"))) {
            let text = with_actions(&entry, ACTIONS);
            j.write(
                &format!("/usr/local/share/applications/{app}"),
                text.as_bytes(),
            )?;
        }
    }
    let hidden = b"[Desktop Entry]\nType=Application\nName=hidden\nHidden=true\n";
    for old in ["tyhelp.desktop", "typhon-center.desktop"] {
        j.write(&format!("/usr/local/share/applications/{old}"), hidden)?;
        // A copy in the user's own menu would win over the one above.
        if let Some(dir) = user_apps {
            let own = dir.join(old);
            if let Some(own) = own.to_str().filter(|_| own.exists()) {
                j.write(own, hidden)?;
            }
        }
    }
    Ok(())
}

/// GNOME Software replaces Typhon Center only if it can reach Flathub.
fn add_flathub(j: &Journal) -> io::Result<bool> {
    if !installed("gnome-software") || !installed("gnome-software-plugin-flatpak") {
        return Ok(false);
    }
    let present = |list: String| list.lines().any(|l| l.trim() == "flathub");
    if !present(output(
        "flatpak",
        &["remotes", "--system", "--columns=name"],
    )?) {
        output(
            "flatpak",
            &[
                "remote-add",
                "--system",
                "flathub",
                "https://dl.flathub.org/repo/flathub.flatpakrepo",
            ],
        )?;
        j.record(&["flathub"])?;
    }
    Ok(true)
}

/// snapd deletes its snaps and saved data when removed, so both are written to the backup first.
fn save_snaps(j: &Journal) -> io::Result<()> {
    if !installed("snapd") {
        return Ok(());
    }
    let names: Vec<String> = output("snap", &["list"])?
        .lines()
        .skip(1)
        .filter_map(|l| l.split_whitespace().next().map(str::to_owned))
        .collect();
    let saved = output("snap", &["saved"])?;
    let mut sets: Vec<&str> = saved
        .lines()
        .skip(1)
        .filter_map(|l| l.split_whitespace().next())
        .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
        .collect();
    sets.dedup();
    fs::create_dir_all(&j.backup)?;
    for set in sets {
        let file = j.backup.join(format!("snapshot-{set}.zip"));
        if !file.exists() {
            let file = file.to_str().ok_or_else(|| io::Error::other("path"))?;
            output("snap", &["export-snapshot", set, file])?;
            println!("  đã lưu bản sao dữ liệu snap số {set}: {file}");
        }
    }
    j.record(&["snaps", &names.join(" ")])
}

fn remove_ubuntu_tools(j: &Journal) -> io::Result<()> {
    let wanted: Vec<&str> = packages::REMOVE
        .iter()
        .copied()
        .filter(|p| installed(p))
        .collect();
    if wanted.is_empty() {
        return Ok(());
    }
    let mut args = vec!["-s", "remove"];
    args.extend(&wanted);
    let removals = packages::removals(&output("apt-get", &args)?);
    let unexpected = packages::unexpected(&removals);
    if !unexpected.is_empty() {
        println!("  BỎ QUA gỡ gói: apt muốn gỡ cả {unexpected:?}");
        return Ok(());
    }
    println!("  sẽ gỡ: {}", removals.join(" "));
    save_snaps(j)?;
    packages::keep_dependencies()?;
    j.record(&["packages", &removals.join(" ")])?;
    args = vec!["remove", "-y"];
    args.extend(&wanted);
    output("apt-get", &args).map(drop)
}

/// The invoking user's menu folder, when run through sudo.
fn user_apps() -> Option<PathBuf> {
    let user = std::env::var("SUDO_USER").ok()?;
    let entry = output("getent", &["passwd", &user]).ok()?;
    Some(Path::new(entry.split(':').nth(5)?).join(".local/share/applications"))
}

fn apply(j: &Journal, deb: Option<&str>) -> io::Result<()> {
    println!("[1] Tên, logo, màn đăng nhập, lời chào");
    brand_files(j)?;
    if !j.live() {
        return menu_entries(j, None);
    }
    if let Some(deb) = deb {
        println!("[2] Cài dịch vụ gói và lệnh typhon");
        if !installed("typhon-pkgd") {
            j.record(&["installed", "typhon-pkgd"])?;
        }
        output(
            "apt-get",
            &["install", "-y", "--reinstall", "--no-remove", deb],
        )?;
    }
    println!("[3] Gỡ công cụ riêng của Ubuntu");
    remove_ubuntu_tools(j)?;
    println!("[4] Chuyển TyHelp và Typhon Center sang app gốc");
    let replacement = output("/usr/bin/typhon", &["doctor"]).is_ok();
    if replacement && add_flathub(j)? {
        menu_entries(j, user_apps().as_deref())?;
    } else {
        println!("  GIỮ TyHelp và Typhon Center: bản thay thế chưa chạy được");
    }
    Ok(())
}

fn undo(j: &Journal) -> io::Result<()> {
    let entries = j.entries()?;
    let mut failed = 0;
    for entry in entries.iter().rev() {
        let words = |i: usize| {
            entry
                .get(i)
                .map(|s| s.split(' ').collect::<Vec<_>>())
                .unwrap_or_default()
        };
        let result = match entry.first().map(String::as_str) {
            Some("packages") => {
                let mut args = vec!["install", "-y"];
                args.extend(words(1));
                output("apt-get", &args).map(drop)
            }
            Some("installed") => output("apt-get", &["remove", "-y", &entry[1]]).map(drop),
            Some("flathub") => output(
                "flatpak",
                &["remote-delete", "--system", "--force", "flathub"],
            )
            .map(drop),
            Some("snaps") => words(1)
                .into_iter()
                .filter(|n| !n.is_empty() && *n != "snapd")
                .try_for_each(|name| output("snap", &["install", name]).map(drop)),
            _ => j.restore(entry),
        };
        if let Err(e) = result {
            failed += 1;
            eprintln!("không hoàn tác được {entry:?}: {e}");
        }
    }
    if failed > 0 {
        return Err(io::Error::other(format!(
            "{failed} mục chưa hoàn tác; sổ ghi được giữ lại"
        )));
    }
    let journal = j.backup.join("journal");
    if journal.exists() {
        fs::rename(journal, j.backup.join("journal.done"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    };
    let journal = Journal::new(Path::new(value("--root").unwrap_or("/")));
    let result = match args.first().map(String::as_str) {
        Some("apply") => apply(&journal, value("--deb")),
        Some("undo") => undo(&journal),
        _ => {
            eprintln!("usage: typhon-rebrand apply|undo [--root DIR] [--deb typhon-pkgd.deb]");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => {
            println!("Xong.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Lỗi: {e}\nHoàn tác phần đã làm: sudo typhon-rebrand undo");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, path: &str, text: &str) {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    #[test]
    fn apply_is_repeatable_and_undo_restores_everything() {
        let root = std::env::temp_dir().join(format!("typhon-rebrand-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let lsb =
            "DISTRIB_ID=Ubuntu\nDISTRIB_CODENAME=resolute\nDISTRIB_DESCRIPTION=\"Ubuntu 26.04\"\n";
        put(&root, "etc/lsb-release", lsb);
        put(&root, "etc/update-motd.d/10-help-text", "#!/bin/sh\n");
        put(&root, "usr/share/pixmaps/ubuntu-logo-text.svg", "<svg/>");
        put(
            &root,
            "usr/share/applications/org.gnome.Yelp.desktop",
            "[Desktop Entry]\nName=Help\nExec=yelp %u\n",
        );
        let j = Journal::new(&root);
        j.set_mode("/etc/update-motd.d/10-help-text", 0o755)
            .unwrap();
        fs::remove_file(j.backup.join("journal")).ok();

        apply(&j, None).unwrap();
        let after = j.entries().unwrap().len();
        apply(&j, None).unwrap();
        assert_eq!(
            j.entries().unwrap().len(),
            after,
            "second run records nothing"
        );

        let read = |p: &str| fs::read_to_string(root.join(p)).unwrap();
        assert!(read("etc/lsb-release").contains("DISTRIB_ID=Typhon\nDISTRIB_CODENAME=resolute\n"));
        let help = read("usr/local/share/applications/org.gnome.Yelp.desktop");
        assert!(help.contains("Actions=typhon-doctor;"), "{help}");
        assert!(read("usr/local/share/applications/tyhelp.desktop").contains("Hidden=true"));

        undo(&j).unwrap();
        assert_eq!(read("etc/lsb-release"), lsb);
        assert_eq!(read("usr/share/pixmaps/ubuntu-logo-text.svg"), "<svg/>");
        assert!(!root
            .join("usr/local/share/applications/tyhelp.desktop")
            .exists());
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(root.join("etc/update-motd.d/10-help-text"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
        fs::remove_dir_all(root).unwrap();
    }
}
