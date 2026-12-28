use crate::context::{
    chown_path, copy_entry_recursive, gid_to_name, is_valid_json, stat_fs_usage, uid_to_name,
    version_cmp, which, Action, RepairContext, RunMode,
};
use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime};

// ══════════════════════════════════════════════════════════════════════════════
// MÔ-ĐUN 1: Ổ ĐĨA & DỌN DẸP HỆ THỐNG AN TOÀN (KHÔNG ĐỤNG /home)
// ══════════════════════════════════════════════════════════════════════════════
pub fn check_and_repair_disk(ctx: &mut RepairContext) {
    let root_path = ctx.path("/");
    let usage = stat_fs_usage(&root_path);
    let used = usage.used_pct;
    let inode_used = usage.inode_pct;

    let mut journal_mb: u64 = 0;
    if ctx.is_real_host() && which("journalctl").is_some() {
        if let Ok(out) = Command::new("journalctl")
            .arg("--disk-usage")
            .env("LC_ALL", "C")
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            journal_mb = parse_journal_disk_usage_mb(&text);
        }
    }

    let crash_dir = ctx.path("/var/crash");
    let crash_files = list_crash_files(&crash_dir);
    let crash_count = crash_files.len();

    let mut disk_problem = false;

    if let Some(u) = used {
        if u >= 90 {
            disk_problem = true;
            ctx.problem(format!(
                "Ổ đĩa hệ thống gần đầy ({u}% đã dùng) — có thể gây màn hình đen và treo máy"
            ));
            if ctx.is_real_host() {
                if ctx.mode == RunMode::Check {
                    println!(
                        "    {}(Sẽ dọn bộ đệm apt, thu gọn journal <=200M và xóa file tạm cũ trong /tmp){}",
                        ctx.palette.dim, ctx.palette.reset
                    );
                } else {
                    let _ = ctx.run_logged_cmd("apt-get", &["clean"]);
                    let _ = ctx.run_logged_cmd("journalctl", &["--vacuum-size=200M"]);
                    clean_temp_dirs_safe(&[Path::new("/tmp"), Path::new("/var/tmp")], 1, 3);
                    for cf in list_crash_files(Path::new("/var/crash")) {
                        let _ = fs::remove_file(cf);
                    }
                    let new_used = stat_fs_usage(&root_path).used_pct.unwrap_or(u);
                    ctx.ok(&format!(
                        "Đã dọn bộ đệm apt, nhật ký cũ và /tmp (ổ đĩa hiện tại: {new_used}%, giữ nguyên 100% /home)"
                    ));
                }
            }
        }
    }

    if !disk_problem {
        if let Some(iu) = inode_used {
            if iu >= 90 {
                disk_problem = true;
                ctx.problem(format!("Bảng chỉ mục tệp (inode) đầy {iu}%"));
                if ctx.is_real_host() && ctx.mode != RunMode::Check {
                    let _ = ctx.run_logged_cmd("apt-get", &["clean"]);
                    clean_temp_dirs_safe(&[Path::new("/tmp"), Path::new("/var/tmp")], 2, 16);
                    ctx.ok("Đã giải phóng các tệp tạm cũ trong /tmp và bộ đệm apt");
                }
            }
        }
    }

    if !disk_problem && journal_mb > 200 {
        disk_problem = true;
        ctx.problem(format!(
            "Nhật ký hệ thống (systemd journal) chiếm {journal_mb}MB (vượt ngưỡng 200MB)"
        ));
        if ctx.is_real_host() {
            ctx.attempt_cmd(
                "Thu gọn nhật ký hệ thống xuống dưới 200MB",
                "journalctl",
                &["--vacuum-size=200M"],
            );
        }
    }

    if !disk_problem && crash_count > 0 {
        disk_problem = true;
        ctx.problem(format!(
            "Có {crash_count} tệp báo lỗi crash cũ trong /var/crash chiếm dung lượng"
        ));
        if ctx.mode != RunMode::Check && ctx.can_write_target() {
            let mut all_removed = true;
            for cf in &crash_files {
                if fs::remove_file(cf).is_err() {
                    all_removed = false;
                }
            }
            if all_removed {
                ctx.ok(&format!(
                    "Đã dọn sạch {crash_count} tệp crash cũ trong /var/crash"
                ));
            } else {
                ctx.bad("dọn /var/crash");
            }
        }
    }

    if ctx.force_cleanup && ctx.mode != RunMode::Check && ctx.is_real_host() && !disk_problem {
        let _ = ctx.run_logged_cmd("apt-get", &["clean"]);
        clean_temp_dirs_safe(&[Path::new("/tmp"), Path::new("/var/tmp")], 3, 16);
        ctx.info_ok(
            "Đã dọn sạch bộ đệm gói /var/cache/apt/archives và tệp /tmp cũ quá 3 ngày (không đụng /home)",
        );
    }

    if !disk_problem {
        let used_str = used
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".to_string());
        ctx.info_ok(&format!(
            "Ổ đĩa thông thoáng ({used_str}% đã dùng, nhật ký {journal_mb}MB, không đầy)"
        ));
    }
}

pub fn parse_journal_disk_usage_mb(text: &str) -> u64 {
    // Example: "Archived and active journals take up 168.5M in the file system."
    for token in text.split_whitespace() {
        let clean = token.trim_matches(|c: char| c == ',' || c == '.');
        if clean.len() < 2 {
            continue;
        }
        let last = clean.as_bytes()[clean.len() - 1];
        if matches!(last, b'B' | b'K' | b'M' | b'G' | b'T' | b'P') {
            let num_part = &clean[..clean.len() - 1];
            if let Ok(val) = num_part.parse::<f64>() {
                let mb = match last {
                    b'G' => val * 1024.0,
                    b'T' => val * 1024.0 * 1024.0,
                    b'M' => val,
                    b'K' => val / 1024.0,
                    _ => 0.0,
                };
                return mb as u64;
            }
        }
    }
    0
}

fn list_crash_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) == Some("crash") && p.is_file() {
            out.push(p);
        }
    }
    out
}

/// Safely clean stale temp entries in `/tmp` and `/var/tmp` on the same device without ever touching
/// X11/ICE/Wayland sockets, X lock files, systemd-private-* directories, or anything outside `/tmp`/`/var/tmp`.
fn clean_temp_dirs_safe(roots: &[&Path], min_age_days: u64, max_depth: usize) {
    let cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs(min_age_days * 86_400))
        .unwrap_or(SystemTime::UNIX_EPOCH);

    for root in roots {
        // Explicit safety fence: ONLY allow /tmp or /var/tmp
        if *root != Path::new("/tmp") && *root != Path::new("/var/tmp") {
            continue;
        }
        let Some(dir) = open_dir_nofollow(root) else {
            continue;
        };
        let Ok(root_meta) = dir.metadata() else {
            continue;
        };
        clean_temp_walk(&dir, root_meta.dev(), cutoff, 1, max_depth);
    }
}

fn open_dir_nofollow(path: &Path) -> Option<fs::File> {
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .ok()
}

/// Runs as root in directories that belong to users, who can swap one for a symbolic link to /etc between
/// a check and its use. So every step goes through the open directory (/proc/self/fd/N), never its path.
fn clean_temp_walk(
    dir: &fs::File,
    root_dev: u64,
    cutoff: SystemTime,
    depth: usize,
    max_depth: usize,
) {
    if depth > max_depth {
        return;
    }
    let held = PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()));
    let Ok(entries) = fs::read_dir(&held) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let path = held.join(&name);
        let name_s = name.to_string_lossy();

        if matches!(
            name_s.as_ref(),
            ".X11-unix" | ".ICE-unix" | ".XIM-unix" | ".font-unix" | ".Test-unix"
        ) {
            continue;
        }
        if name_s.starts_with(".X") && name_s.ends_with("-lock") {
            continue;
        }
        if name_s.starts_with("systemd-private-") || name_s.starts_with("wayland-") {
            continue;
        }

        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.dev() != root_dev {
            continue;
        }

        let is_old = meta.modified().map(|m| m < cutoff).unwrap_or(false);

        if meta.file_type().is_dir() {
            if let Some(sub) = open_dir_nofollow(&path) {
                // What was opened, not what was looked at: another file system may be there by now.
                if sub.metadata().is_ok_and(|m| m.dev() == root_dev) {
                    clean_temp_walk(&sub, root_dev, cutoff, depth + 1, max_depth);
                }
            }
            if is_old {
                // Only remove directory if now empty
                let _ = fs::remove_dir(&path);
            }
        } else if is_old {
            let _ = fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod temp_tests {
    use super::*;

    #[test]
    fn cleans_old_files_and_never_follows_a_link() {
        let base = std::env::temp_dir().join(format!("typhon-clean-{}", std::process::id()));
        let (root, outside) = (base.join("root"), base.join("outside"));
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        for f in [root.join("sub/old"), outside.join("keep")] {
            fs::write(f, "x").unwrap();
        }
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        assert!(open_dir_nofollow(&root.join("link")).is_none());

        let dir = open_dir_nofollow(&root).unwrap();
        // The directory is swapped for a link after it was opened: the walk stays in the one it holds.
        fs::rename(&root, base.join("moved")).unwrap();
        std::os::unix::fs::symlink(&outside, &root).unwrap();
        let later = SystemTime::now() + Duration::from_secs(60);
        clean_temp_walk(&dir, dir.metadata().unwrap().dev(), later, 1, 16);

        assert!(outside.join("keep").exists());
        assert!(!base.join("moved/sub").exists());
        fs::remove_dir_all(&base).unwrap();
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// MÔ-ĐUN 2: GÓI PHẦN MỀM, KHÓA DPKG/APT BỊ KẸT & PHỤ THUỘC HỎNG
// ══════════════════════════════════════════════════════════════════════════════
fn apt_processes_running() -> bool {
    if let Ok(entries) = fs::read_dir("/proc") {
        for e in entries.flatten() {
            let fname = e.file_name();
            let s = fname.to_string_lossy();
            if !s.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if let Ok(comm) = fs::read_to_string(e.path().join("comm")) {
                let name = comm.trim();
                if matches!(name, "apt" | "apt-get" | "aptitude" | "dpkg" | "synaptic") {
                    return true;
                }
            }
        }
    }
    if which("fuser").is_some() {
        if let Ok(status) = Command::new("fuser")
            .args([
                "/var/lib/dpkg/lock",
                "/var/lib/dpkg/lock-frontend",
                "/var/lib/apt/lists/lock",
                "/var/cache/apt/archives/lock",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if status.success() {
                return true;
            }
        }
    }
    false
}

pub fn check_and_repair_packages(ctx: &mut RepairContext) {
    if which("dpkg").is_none() {
        ctx.info_note("Không tìm thấy công cụ dpkg trên hệ thống này");
        return;
    }

    let running = ctx.is_real_host() && apt_processes_running();

    let mut dirty_updates = false;
    let updates_dir = ctx.path("/var/lib/dpkg/updates");
    if let Ok(entries) = fs::read_dir(&updates_dir) {
        for e in entries.flatten() {
            let name = e.file_name();
            let s = name.to_string_lossy();
            if !s.is_empty()
                && s.chars().all(|c| c.is_ascii_digit())
                && e.path().is_file()
            {
                dirty_updates = true;
                break;
            }
        }
    }

    let audit_out = {
        let mut cmd = Command::new("dpkg");
        cmd.env("LC_ALL", "C");
        if !ctx.root.is_empty() {
            cmd.arg(format!("--root={}", ctx.root));
        }
        cmd.arg("--audit")
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };

    let mut apt_broken = false;
    if ctx.root.is_empty() && which("apt-get").is_some() {
        let ok = Command::new("apt-get")
            .args(["-o", "Debug::NoLocking=1", "check"])
            .env("LC_ALL", "C")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(true);
        if !ok {
            apt_broken = true;
        }
    }

    if running {
        ctx.info_note(
            "Đang có tiến trình cài đặt phần mềm (apt/dpkg) chạy nền — bỏ qua gỡ khóa để đảm bảo an toàn",
        );
        return;
    }

    let mut pkg_problem = false;
    if dirty_updates || !audit_out.is_empty() || apt_broken {
        pkg_problem = true;
        if dirty_updates {
            ctx.problem(
                "Tiến trình cài gói (dpkg) trước đó bị ngắt đột ngột làm kẹt khóa hoặc cấu hình dở",
            );
        } else if !audit_out.is_empty() {
            ctx.problem("Có gói phần mềm cài đặt dở dang hoặc chưa cấu hình xong");
        } else {
            ctx.problem("Có gói phần mềm bị thiếu hoặc xung đột phụ thuộc (broken dependencies)");
        }

        if ctx.is_real_host() {
            if ctx.mode == RunMode::Check {
                println!(
                    "    {}(Sẽ gỡ khóa dpkg/apt bị kẹt, chạy dpkg --configure -a và apt-get install -f){}",
                    ctx.palette.dim, ctx.palette.reset
                );
            } else {
                for lk in [
                    "/var/lib/dpkg/lock-frontend",
                    "/var/lib/dpkg/lock",
                    "/var/lib/apt/lists/lock",
                    "/var/cache/apt/archives/lock",
                ] {
                    let p = Path::new(lk);
                    if p.exists() {
                        ctx.backup(p);
                        let _ = fs::remove_file(p);
                    }
                }

                let dpkg_ok = ctx.run_logged_cmd(
                    "dpkg",
                    &["--configure", "-a", "--force-confdef", "--force-confold"],
                );
                let apt_ok = dpkg_ok
                    && ctx.run_logged_cmd(
                        "apt-get",
                        &[
                            "-y",
                            "-o",
                            "Dpkg::Options::=--force-confdef",
                            "-o",
                            "Dpkg::Options::=--force-confold",
                            "--no-remove",
                            "-f",
                            "install",
                        ],
                    );
                if apt_ok {
                    ctx.ok("Đã mở khóa dpkg/apt, cấu hình hoàn tất và sửa sạch các gói phần mềm lỗi");
                } else {
                    ctx.bad("dpkg --configure -a / apt-get install -f");
                }
            }
        }
    }

    if !pkg_problem {
        ctx.info_ok(
            "Hệ thống gói phần mềm (dpkg/apt) sạch sẽ, không bị kẹt khóa hay lỗi phụ thuộc",
        );
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// MÔ-ĐUN 3: HỆ THỐNG CỐT LÕI (QUYỀN /tmp, SUDOERS, DBUS, POLKIT, SYSTEMD, /home)
// ══════════════════════════════════════════════════════════════════════════════
pub fn check_and_repair_system(ctx: &mut RepairContext) {
    let mut sys_problem = false;

    // 3.1. Quyền /tmp và /var/tmp (bắt buộc phải là 1777)
    for td in ["/tmp", "/var/tmp"] {
        let target = ctx.path(td);
        let Ok(meta) = fs::metadata(&target) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let mode = meta.permissions().mode() & 0o7777;
        let mode_oct = format!("{mode:o}");
        let owner = format!("{}:{}", uid_to_name(meta.uid()), gid_to_name(meta.gid()));
        let wrong_owner = ctx.is_root && (meta.uid() != 0 || meta.gid() != 0);
        if mode != 0o1777 || wrong_owner {
            sys_problem = true;
            ctx.problem(format!(
                "Thư mục hệ thống {td} bị sai quyền ({mode_oct}, chủ sở hữu {owner} — chuẩn là 1777 root:root)"
            ));
            if ctx.mode != RunMode::Check && ctx.can_write_target() {
                let chown_ok = !ctx.is_root || chown_path(&target, 0, 0, true).is_ok();
                let chmod_ok =
                    fs::set_permissions(&target, fs::Permissions::from_mode(0o1777)).is_ok();
                if chown_ok && chmod_ok {
                    ctx.ok(&format!("Khôi phục quyền chuẩn 1777 cho {td}"));
                } else {
                    ctx.bad(&format!("chmod 1777 {td}"));
                }
            }
        }
    }

    // 3.2. Kiểm tra bit SUID của pkexec và sudo (theo dõi symlink tới sudo-rs)
    if ctx.root.is_empty() {
        for bin in ["/usr/bin/pkexec", "/usr/bin/sudo"] {
            let bin_path = Path::new(bin);
            if !bin_path.exists() {
                continue;
            }
            let real_bin = fs::canonicalize(bin_path).unwrap_or_else(|_| bin_path.to_path_buf());
            let Ok(meta) = fs::metadata(&real_bin) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let bmode = meta.permissions().mode() & 0o7777;
            let bmode_oct = format!("{bmode:o}");
            let bowner = format!("{}:{}", uid_to_name(meta.uid()), gid_to_name(meta.gid()));
            if bmode != 0o4755 || meta.uid() != 0 || meta.gid() != 0 {
                sys_problem = true;
                ctx.problem(format!(
                    "Công cụ cấp quyền {bin} ({}) bị mất quyền SUID ({bmode_oct} {bowner} — chuẩn 4755 root:root)",
                    real_bin.display()
                ));
                if ctx.mode != RunMode::Check && ctx.is_root {
                    let ok = chown_path(&real_bin, 0, 0, true).is_ok()
                        && fs::set_permissions(&real_bin, fs::Permissions::from_mode(0o4755))
                            .is_ok();
                    if ok {
                        ctx.ok(&format!("Đã khôi phục quyền SUID 4755 cho {bin}"));
                    } else {
                        ctx.bad(&format!("khôi phục SUID {bin}"));
                    }
                }
            }
        }
    }

    // 3.3. Kiểm tra /etc/sudoers và /etc/sudoers.d/*
    let has_visudo = which("visudo").is_some();
    if ctx.can_write_target() {
        // When running as root (or inside TYPHON_ROOT sandbox), inspect sudoers.d permissions & syntax
        let sudoers_d = ctx.path("/etc/sudoers.d");
        if let Ok(entries) = fs::read_dir(&sudoers_d) {
            let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            files.sort();
            for sf in files {
                let Ok(meta) = fs::symlink_metadata(&sf) else {
                    continue;
                };
                if !meta.is_file() {
                    continue;
                }
                let fname = sf
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if fname == "README" {
                    continue;
                }

                let smode = meta.permissions().mode() & 0o7777;
                if smode != 0o440 && smode != 0o400 && smode != 0o640 {
                    sys_problem = true;
                    ctx.problem(format!(
                        "Tệp phân quyền {} có quyền truy cập không an toàn ({smode:o}) khiến sudo từ chối đọc",
                        sf.display()
                    ));
                    if ctx.mode != RunMode::Check {
                        ctx.backup(&sf);
                        let chown_ok = !ctx.is_root || chown_path(&sf, 0, 0, true).is_ok();
                        let chmod_ok =
                            fs::set_permissions(&sf, fs::Permissions::from_mode(0o440)).is_ok();
                        if chown_ok && chmod_ok {
                            ctx.ok(&format!("Đã đặt lại quyền chuẩn 0440 cho {}", sf.display()));
                        } else {
                            ctx.bad(&format!("chmod 0440 {}", sf.display()));
                        }
                    }
                }

                if has_visudo && ctx.is_root && !visudo_check(&sf) {
                    sys_problem = true;
                    ctx.problem(format!(
                        "Tệp sudoers {} bị lỗi cú pháp (gây khóa hoàn toàn lệnh sudo trên máy)",
                        sf.display()
                    ));
                    if ctx.mode != RunMode::Check {
                        ctx.backup(&sf);
                        let removed_dir = ctx.bk_dir.join("removed");
                        let _ = fs::create_dir_all(&removed_dir);
                        let dest = removed_dir.join(&fname);
                        if move_file_safe(&sf, &dest).is_ok() {
                            ctx.ok(&format!(
                                "Đã sao lưu và tách tệp sudoers lỗi {fname} vào {}/",
                                removed_dir.display()
                            ));
                        } else {
                            ctx.bad(&format!("di chuyển {}", sf.display()));
                        }
                    }
                }
            }
        }

        let main_sudoers = ctx.path("/etc/sudoers");
        if has_visudo && ctx.is_root && main_sudoers.is_file() && !visudo_check(&main_sudoers) {
            sys_problem = true;
            ctx.problem("Tệp /etc/sudoers chính bị lỗi cú pháp");
            let good = find_good_sudoers_backup(&ctx.backups_dir);
            if ctx.mode == RunMode::Check {
                let disp = good
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "chưa có".to_string());
                println!(
                    "    {}(Bản sao lưu hợp lệ tìm thấy: {}){}",
                    ctx.palette.dim, disp, ctx.palette.reset
                );
            } else if let Some(good_path) = good {
                ctx.backup(&main_sudoers);
                if fs::copy(&good_path, &main_sudoers).is_ok()
                    && chown_path(&main_sudoers, 0, 0, true).is_ok()
                    && fs::set_permissions(&main_sudoers, fs::Permissions::from_mode(0o440)).is_ok()
                {
                    ctx.ok("Đã khôi phục /etc/sudoers từ bản sao lưu chuẩn");
                } else {
                    ctx.bad("khôi phục /etc/sudoers");
                }
            } else {
                ctx.bad("không tìm thấy bản sao lưu tốt cho /etc/sudoers");
            }
        }
    } else if has_visudo {
        ctx.info_note("Bỏ qua kiểm tra sâu cú pháp /etc/sudoers (chạy với sudo để kiểm tra mục này)");
    }

    // 3.4. Kiểm tra quyền thư mục nhà /home/<user> & cấu hình đăng nhập cá nhân (KHÔNG BAO GIỜ xóa tệp nào)
    let passwd_path = ctx.path("/etc/passwd");
    if ctx.is_root && passwd_path.is_file() {
        for user_rec in parse_passwd_regular_users(&passwd_path) {
            let h = ctx.path(&user_rec.home);
            let Ok(h_meta) = fs::metadata(&h) else {
                continue;
            };
            if !h_meta.is_dir() {
                continue;
            }
            let hmode = h_meta.permissions().mode() & 0o7777;
            if (hmode & 0o700) != 0o700 {
                sys_problem = true;
                ctx.problem(format!(
                    "Thư mục nhà {} của tài khoản {} bị mất quyền truy cập ({hmode:o})",
                    user_rec.home, user_rec.name
                ));
                let desc = format!(
                    "Khôi phục quyền đọc/ghi cho chủ thư mục {}",
                    user_rec.home
                );
                if ctx.mode == RunMode::Check {
                    println!(
                        "    {}(Chế độ kiểm tra — chạy sửa lỗi để tự khắc phục: {}){}",
                        ctx.palette.dim, desc, ctx.palette.reset
                    );
                } else if fs::set_permissions(&h, fs::Permissions::from_mode(hmode | 0o700))
                    .is_ok()
                {
                    ctx.ok(&desc);
                } else {
                    ctx.bad(&desc);
                }
            }

            let mut check_paths = Vec::new();
            let max_depth = if !ctx.root.is_empty() {
                check_paths.push(h.clone());
                usize::MAX
            } else {
                if h_meta.uid() != user_rec.uid {
                    check_paths.push(h.clone());
                }
                for rel in [
                    ".Xauthority",
                    ".ICEauthority",
                    ".profile",
                    ".bashrc",
                    ".zshrc",
                    ".config",
                    ".local/share/keyrings",
                    ".dbus",
                    ".gnupg",
                    ".ssh",
                ] {
                    let p = h.join(rel);
                    if fs::symlink_metadata(&p).is_ok() {
                        check_paths.push(p);
                    }
                }
                3
            };

            if !check_paths.is_empty() {
                let home_dev = h_meta.dev();
                let mut stray: Option<PathBuf> = None;
                for cp in &check_paths {
                    if let Some(found) = find_first_stray_owner(cp, user_rec.uid, home_dev, 0, max_depth) {
                        stray = Some(found);
                        break;
                    }
                }

                if let Some(stray_path) = stray {
                    sys_problem = true;
                    ctx.problem(format!(
                        "Trong cấu hình cá nhân của {} có tệp bị lệch chủ sở hữu (ví dụ: {})",
                        user_rec.name,
                        stray_path.display()
                    ));
                    if ctx.mode != RunMode::Check {
                        if !ctx.root.is_empty() {
                            if fix_stray_owners_recursive(&h, user_rec.uid, user_rec.gid, home_dev) {
                                ctx.ok(&format!(
                                    "Đã trả lại quyền sở hữu tệp trong {} cho {}",
                                    user_rec.home, user_rec.name
                                ));
                            } else {
                                ctx.bad(&format!("chown {}", user_rec.home));
                            }
                        } else {
                            let mut all_ok = chown_path(&h, user_rec.uid, user_rec.gid, true).is_ok();
                            for cp in &check_paths {
                                if !fix_stray_owners_recursive(
                                    cp,
                                    user_rec.uid,
                                    user_rec.gid,
                                    home_dev,
                                ) {
                                    all_ok = false;
                                }
                            }
                            if all_ok {
                                ctx.ok(&format!(
                                    "Đã trả lại quyền sở hữu cấu hình đăng nhập cho {}",
                                    user_rec.name
                                ));
                            } else {
                                ctx.bad(&format!("chown cấu hình {}", user_rec.home));
                            }
                        }
                    }
                }
            }
        }
    }

    // 3.5. Kiểm tra dịch vụ nền tảng D-Bus, Polkit và systemd failed units
    let has_systemctl = which("systemctl").is_some();
    if ctx.is_real_host() && has_systemctl {
        if !systemctl_quiet(&["is-active", "--quiet", "dbus.service"]) {
            sys_problem = true;
            ctx.problem("Dịch vụ giao tiếp hệ thống D-Bus đang dừng");
            ctx.attempt_cmd(
                "Khởi động lại dịch vụ D-Bus",
                "systemctl",
                &["start", "dbus.service"],
            );
        }

        if systemctl_stdout(&["is-enabled", "polkit.service"]).contains("masked") {
            sys_problem = true;
            ctx.problem("Dịch vụ xác thực quyền Polkit đang bị khóa (masked)");
            if ctx.mode == RunMode::Check {
                println!(
                    "    {}(Chế độ kiểm tra — chạy sửa lỗi để tự khắc phục: Mở khóa và khởi động lại Polkit){}",
                    ctx.palette.dim, ctx.palette.reset
                );
            } else if ctx.run_logged_cmd("systemctl", &["unmask", "polkit.service"])
                && ctx.run_logged_cmd("systemctl", &["start", "polkit.service"])
            {
                ctx.ok("Mở khóa và khởi động lại Polkit");
            } else {
                ctx.bad("Mở khóa và khởi động lại Polkit");
            }
        }
    }

    if ctx.root.is_empty() && has_systemctl {
        let failed_units = list_systemd_failed_units();
        if !failed_units.is_empty() {
            sys_problem = true;
            let joined = failed_units.join(" ");
            ctx.problem(format!(
                "Có dịch vụ hệ thống (systemd) đang ở trạng thái lỗi: {joined}"
            ));
            if ctx.is_real_host() && ctx.mode != RunMode::Check {
                let _ = ctx.run_logged_cmd("systemctl", &["reset-failed"]);
                for u in &failed_units {
                    if matches!(
                        u.as_str(),
                        "NetworkManager.service"
                            | "systemd-resolved.service"
                            | "polkit.service"
                            | "fprintd.service"
                            | "tyhelpd.service"
                            | "typhon-pkgd.service"
                            | "typhon-powerd-system.service"
                            | "bluetooth.service"
                    ) {
                        let _ = ctx.run_logged_cmd("systemctl", &["restart", u]);
                    }
                }
                ctx.ok("Đã đặt lại trạng thái lỗi (reset-failed) và phục hồi dịch vụ hệ thống");
            }
        }
    }

    if !sys_problem {
        ctx.info_ok(
            "Quyền hệ thống (/tmp, /var/tmp, SUID, sudoers, D-Bus, Polkit, systemd) đều chuẩn xác",
        );
    }
}

#[derive(Debug)]
struct PasswdUser {
    name: String,
    uid: u32,
    gid: u32,
    home: String,
}

fn parse_passwd_regular_users(passwd_file: &Path) -> Vec<PasswdUser> {
    let mut users = Vec::new();
    let Ok(content) = fs::read_to_string(passwd_file) else {
        return users;
    };
    for line in content.lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() < 6 {
            continue;
        }
        let Ok(uid) = parts[2].parse::<u32>() else {
            continue;
        };
        let Ok(gid) = parts[3].parse::<u32>() else {
            continue;
        };
        if (1000..60000).contains(&uid) && !parts[5].is_empty() {
            users.push(PasswdUser {
                name: parts[0].to_string(),
                uid,
                gid,
                home: parts[5].to_string(),
            });
        }
    }
    users
}

fn find_first_stray_owner(
    path: &Path,
    expected_uid: u32,
    expected_dev: u64,
    depth: usize,
    max_depth: usize,
) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.dev() != expected_dev {
        return None;
    }
    if meta.uid() != expected_uid {
        return Some(path.to_path_buf());
    }
    if depth >= max_depth || !meta.file_type().is_dir() {
        return None;
    }
    let entries = fs::read_dir(path).ok()?;
    for entry in entries.flatten() {
        if let Some(found) = find_first_stray_owner(
            &entry.path(),
            expected_uid,
            expected_dev,
            depth + 1,
            max_depth,
        ) {
            return Some(found);
        }
    }
    None
}

fn fix_stray_owners_recursive(path: &Path, uid: u32, gid: u32, expected_dev: u64) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return true;
    };
    if meta.dev() != expected_dev {
        return true;
    }
    let mut ok = true;
    if meta.uid() != uid && chown_path(path, uid, gid, false).is_err() {
        ok = false;
    }
    if meta.file_type().is_dir() {
        if let Ok(entries) = fs::read_dir(path) {
            for e in entries.flatten() {
                if !fix_stray_owners_recursive(&e.path(), uid, gid, expected_dev) {
                    ok = false;
                }
            }
        }
    }
    ok
}

fn visudo_check(path: &Path) -> bool {
    Command::new("visudo")
        .args(["-cq", "-f"])
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(true)
}

fn find_good_sudoers_backup(backups_dir: &Path) -> Option<PathBuf> {
    let mut dirs = list_backup_dirs_sorted_desc(backups_dir);
    for d in dirs.drain(..) {
        let candidate = d.join("etc/sudoers");
        if candidate.is_file() && visudo_check(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub fn list_backup_dirs_sorted_desc(backups_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(backups_dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with("typhon-") || !p.is_dir() {
                return None;
            }
            let mtime = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            Some((mtime, p))
        })
        .collect();
    dirs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    dirs.into_iter().map(|(_, p)| p).collect()
}

fn move_file_safe(src: &Path, dst: &Path) -> std::io::Result<()> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    copy_entry_recursive(src, dst)?;
    if src.is_dir() {
        fs::remove_dir_all(src)
    } else {
        fs::remove_file(src)
    }
}

pub fn systemctl_quiet(args: &[&str]) -> bool {
    Command::new("systemctl")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn systemctl_stdout(args: &[&str]) -> String {
    Command::new("systemctl")
        .args(args)
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn list_systemd_failed_units() -> Vec<String> {
    let out = systemctl_stdout(&["--failed", "--no-legend", "--plain"]);
    out.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|u| !u.is_empty())
        .map(ToString::to_string)
        .collect()
}

// ══════════════════════════════════════════════════════════════════════════════
// MÔ-ĐUN 4: GIAO DIỆN DESKTOP, MÀN HÌNH ĐEN, GDM3, GNOME SHELL & TIỆN ÍCH TYPHON
// ══════════════════════════════════════════════════════════════════════════════
pub fn check_and_repair_desktop(ctx: &mut RepairContext) {
    let mut desk_problem = false;
    let has_systemctl = which("systemctl").is_some();

    // 4.1. Kiểm tra GDM3 / Display Manager
    if ctx.root.is_empty() && has_systemctl {
        if systemctl_stdout(&["is-enabled", "gdm3.service"]).contains("masked") {
            desk_problem = true;
            ctx.problem("Màn hình đăng nhập đồ họa GDM3 đang bị khóa (masked)");
            if ctx.is_real_host() {
                if ctx.mode == RunMode::Check {
                    println!(
                        "    {}(Chế độ kiểm tra — chạy sửa lỗi để tự khắc phục: Mở khóa và kích hoạt GDM3){}",
                        ctx.palette.dim, ctx.palette.reset
                    );
                } else {
                    let _ = ctx.run_logged_cmd("systemctl", &["unmask", "gdm3.service", "gdm.service"]);
                    if ctx.run_logged_cmd("systemctl", &["enable", "gdm3.service"]) {
                        ctx.ok("Mở khóa và kích hoạt GDM3");
                    } else {
                        ctx.bad("Mở khóa và kích hoạt GDM3");
                    }
                }
            }
        } else if !systemctl_quiet(&["is-enabled", "display-manager.service"])
            && (Path::new("/lib/systemd/system/gdm3.service").is_file()
                || Path::new("/usr/lib/systemd/system/gdm3.service").is_file())
        {
            desk_problem = true;
            ctx.problem("Màn hình đăng nhập (display-manager / GDM3) chưa được bật khi khởi động");
            if ctx.is_real_host() {
                ctx.attempt_cmd(
                    "Kích hoạt màn hình đăng nhập GDM3",
                    "ln",
                    &[
                        "-sf",
                        "/lib/systemd/system/gdm3.service",
                        "/etc/systemd/system/display-manager.service",
                    ],
                );
            }
        }

        let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
        let in_grub_repair = ctx.action == Action::GrubBoot
            || cmdline_has_typhon_flag(&cmdline, "typhon.repair")
            || cmdline_has_typhon_flag(&cmdline, "typhon.undo");
        if !in_grub_repair && systemctl_quiet(&["is-failed", "--quiet", "gdm3.service"]) {
            desk_problem = true;
            ctx.problem("Dịch vụ màn hình đồ họa GDM3 đang bị sập (gây màn hình đen)");
            if ctx.is_real_host() {
                if ctx.mode == RunMode::Check {
                    println!(
                        "    {}(Chế độ kiểm tra — chạy sửa lỗi để tự khắc phục: Khởi động lại màn hình đồ họa GDM3){}",
                        ctx.palette.dim, ctx.palette.reset
                    );
                } else {
                    let _ = ctx.run_logged_cmd("systemctl", &["reset-failed", "gdm3.service"]);
                    if ctx.run_logged_cmd("systemctl", &["restart", "gdm3.service"]) {
                        ctx.ok("Khởi động lại màn hình đồ họa GDM3");
                    } else {
                        ctx.bad("Khởi động lại màn hình đồ họa GDM3");
                    }
                }
            }
        }
    }

    // Kiểm tra /etc/gdm3/custom.conf
    let gdm_conf = ctx.path("/etc/gdm3/custom.conf");
    if gdm_conf.is_file() {
        let content = fs::read_to_string(&gdm_conf).unwrap_or_default();
        let has_daemon_header = content.lines().any(|l| l.starts_with("[daemon]"));
        if !has_daemon_header {
            desk_problem = true;
            ctx.problem("Tệp cấu hình Wayland/Xorg của GDM3 (/etc/gdm3/custom.conf) bị hỏng cấu trúc");
            if ctx.mode != RunMode::Check && ctx.can_write_target() {
                ctx.backup(&gdm_conf);
                let restored = "# GDM configuration storage (restored by Typhon Help)\n[daemon]\n#WaylandEnable=false\n\n[security]\n\n[xdmcp]\n\n[chooser]\n\n[debug]\n";
                if fs::write(&gdm_conf, restored).is_ok() {
                    ctx.ok("Đã khôi phục cấu hình Wayland/Xorg mặc định cho /etc/gdm3/custom.conf");
                } else {
                    ctx.bad("khôi phục /etc/gdm3/custom.conf");
                }
            }
        }
    }

    // 4.2. Kiểm tra cơ sở dữ liệu dconf hệ thống
    let dconf_local_d = ctx.path("/etc/dconf/db/local.d");
    if dconf_local_d.is_dir() {
        let mut need_dconf = false;
        let dconf_profile = ctx.path("/etc/dconf/profile/user");
        let profile_ok = fs::read_to_string(&dconf_profile)
            .map(|s| s.lines().any(|l| l == "system-db:local"))
            .unwrap_or(false);

        if !profile_ok {
            need_dconf = true;
            desk_problem = true;
            ctx.problem(
                "Cấu hình giao diện hệ thống (/etc/dconf/profile/user) thiếu liên kết system-db:local",
            );
            if ctx.mode != RunMode::Check && ctx.can_write_target() {
                if let Some(p) = dconf_profile.parent() {
                    let _ = fs::create_dir_all(p);
                }
                ctx.backup(&dconf_profile);
                if fs::write(&dconf_profile, "user-db:user\nsystem-db:local\n").is_ok() {
                    ctx.ok("Đã khôi phục /etc/dconf/profile/user");
                } else {
                    ctx.bad("khôi phục /etc/dconf/profile/user");
                }
            }
        }

        let dconf_local_db = ctx.path("/etc/dconf/db/local");
        if !file_non_empty(&dconf_local_db) || dir_has_newer_file(&dconf_local_d, &dconf_local_db) {
            need_dconf = true;
        }

        if need_dconf {
            desk_problem = true;
            ctx.problem("Cơ sở dữ liệu cấu hình giao diện dconf chưa được cập nhật mới nhất");
            if ctx.is_real_host() && which("dconf").is_some() {
                ctx.attempt_cmd("Cập nhật cơ sở dữ liệu dconf toàn hệ thống", "dconf", &["update"]);
            }
        } else if ctx.action == Action::Desktop
            && ctx.is_real_host()
            && which("dconf").is_some()
            && ctx.mode != RunMode::Check
        {
            let _ = ctx.run_logged_cmd("dconf", &["update"]);
        }
    }

    // 4.3. Kiểm tra & biên dịch lại GSettings schemas hệ thống & extensions
    if which("glib-compile-schemas").is_some() {
        let sys_schemas = ctx.path("/usr/share/glib-2.0/schemas");
        let sys_compiled = sys_schemas.join("gschemas.compiled");
        if sys_schemas.is_dir() && !file_non_empty(&sys_compiled) {
            desk_problem = true;
            ctx.problem(
                "Thiếu bảng biên dịch GSettings schemas trung tâm (/usr/share/glib-2.0/schemas)",
            );
            if ctx.can_write_target() {
                let s = sys_schemas.to_string_lossy().into_owned();
                ctx.attempt_cmd(
                    "Biên dịch lại GSettings schemas hệ thống",
                    "glib-compile-schemas",
                    &[&s],
                );
            }
        }

        for base_rel in [
            "/usr/share/gnome-shell/typhon",
            "/usr/share/gnome-shell/extensions",
        ] {
            let base = ctx.path(base_rel);
            let Ok(entries) = fs::read_dir(&base) else {
                continue;
            };
            let mut ext_dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            ext_dirs.sort();
            for ext_dir in ext_dirs {
                let sdir = ext_dir.join("schemas");
                if !sdir.is_dir() {
                    continue;
                }
                let xml_files = list_files_with_suffix(&sdir, ".gschema.xml");
                if xml_files.is_empty() {
                    continue;
                }
                let compiled = sdir.join("gschemas.compiled");
                let compiled_mtime = fs::metadata(&compiled).and_then(|m| m.modified()).ok();
                let need_compile = if !file_non_empty(&compiled) {
                    true
                } else if let Some(cm) = compiled_mtime {
                    xml_files.iter().any(|xf| {
                        fs::metadata(xf)
                            .and_then(|m| m.modified())
                            .map(|xm| xm > cm)
                            .unwrap_or(false)
                    })
                } else {
                    true
                };

                let ext_name = ext_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();

                if need_compile {
                    desk_problem = true;
                    ctx.problem(format!(
                        "Tiện ích GNOME {ext_name} thiếu hoặc cũ tệp schemas đã biên dịch"
                    ));
                    if ctx.can_write_target() {
                        let sdir_s = sdir.to_string_lossy().into_owned();
                        ctx.attempt_cmd(
                            &format!("Biên dịch lại schemas cho {ext_name}"),
                            "glib-compile-schemas",
                            &[&sdir_s],
                        );
                    }
                } else if ctx.action == Action::Desktop
                    && ctx.mode != RunMode::Check
                    && ctx.can_write_target()
                {
                    let sdir_s = sdir.to_string_lossy().into_owned();
                    let _ = ctx.run_logged_cmd("glib-compile-schemas", &[&sdir_s]);
                }
            }
        }
    }

    // 4.4. Kiểm tra tính toàn vẹn của tiện ích Typhon & GNOME Shell Extensions (built-in JSON parser!)
    for (base_rel, base_label) in [
        ("/usr/share/gnome-shell/typhon", "typhon"),
        ("/usr/share/gnome-shell/extensions", "extensions"),
    ] {
        let ext_base = ctx.path(base_rel);
        let Ok(entries) = fs::read_dir(&ext_base) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for d in dirs {
            if !d.is_dir() {
                continue;
            }
            let meta_json = d.join("metadata.json");
            let ext_js = d.join("extension.js");
            if !meta_json.is_file() && !ext_js.is_file() {
                continue;
            }
            let name = d
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();

            let broken = if !meta_json.is_file() || !file_non_empty(&ext_js) {
                true
            } else {
                match fs::read_to_string(&meta_json) {
                    Ok(raw) => !is_valid_json(&raw),
                    Err(_) => true,
                }
            };

            if !broken {
                continue;
            }

            desk_problem = true;
            ctx.problem(format!(
                "Tiện ích giao diện {name} trong {base_label} bị hỏng metadata.json hoặc extension.js"
            ));

            let saved = find_saved_extension_backup(&ctx.backups_dir, base_rel, &name);
            if ctx.mode == RunMode::Check {
                let disp = saved
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| {
                        "sẽ cô lập tiện ích hỏng để tránh sập màn hình".to_string()
                    });
                println!(
                    "    {}(Bản sao lưu tìm thấy: {}){}",
                    ctx.palette.dim, disp, ctx.palette.reset
                );
            } else if ctx.can_write_target() {
                ctx.backup(&d);
                if let Some(saved_dir) = saved {
                    let target_dir = ext_base.join(&name);
                    if fs::remove_dir_all(&target_dir).is_ok()
                        && copy_entry_recursive(&saved_dir, &target_dir).is_ok()
                    {
                        ctx.ok(&format!(
                            "Đã khôi phục tiện ích {name} từ bản sao lưu an toàn"
                        ));
                    } else {
                        ctx.bad(&format!("khôi phục tiện ích {name}"));
                    }
                } else if base_label == "extensions" {
                    let disabled_dir = ctx.bk_dir.join("disabled-extensions");
                    let _ = fs::create_dir_all(&disabled_dir);
                    let dest = disabled_dir.join(&name);
                    if move_file_safe(&d, &dest).is_ok() {
                        ctx.ok(&format!(
                            "Đã tách tiện ích lỗi {name} vào {}/ để cứu giao diện",
                            disabled_dir.display()
                        ));
                    } else {
                        ctx.bad(&format!("cô lập tiện ích {name}"));
                    }
                } else {
                    ctx.bad(&format!("không có bản sao lưu gốc cho tiện ích lõi {name}"));
                }
            }
        }
    }

    // 4.5. Kiểm tra cờ tắt extension & Dynamic Island (isled.service) của người dùng đang đăng nhập
    if ctx.is_real_host() && which("runuser").is_some() {
        for user_rec in parse_passwd_regular_users(Path::new("/etc/passwd")) {
            if !Path::new(&user_rec.home).is_dir() {
                continue;
            }
            let rdir = format!("/run/user/{}", user_rec.uid);
            let bus_path = format!("{rdir}/bus");
            let is_socket = fs::symlink_metadata(&bus_path)
                .map(|m| (m.mode() & libc::S_IFMT) == libc::S_IFSOCK)
                .unwrap_or(false);
            if !Path::new(&rdir).is_dir() || !is_socket {
                continue;
            }

            let dbus_addr = format!("unix:path={bus_path}");
            let xdg_env = format!("XDG_RUNTIME_DIR={rdir}");
            let dbus_env = format!("DBUS_SESSION_BUS_ADDRESS={dbus_addr}");

            let ext_disabled = Command::new("runuser")
                .args([
                    "-u",
                    &user_rec.name,
                    "--",
                    "env",
                    &xdg_env,
                    &dbus_env,
                    "gsettings",
                    "get",
                    "org.gnome.shell",
                    "disable-user-extensions",
                ])
                .stderr(Stdio::null())
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
                .unwrap_or(false);

            if ext_disabled {
                desk_problem = true;
                ctx.problem(format!(
                    "Toàn bộ tiện ích giao diện Typhon của tài khoản {} đang bị tắt (disable-user-extensions=true)",
                    user_rec.name
                ));
                if ctx.mode != RunMode::Check {
                    if ctx.run_logged_cmd(
                        "runuser",
                        &[
                            "-u",
                            &user_rec.name,
                            "--",
                            "env",
                            &xdg_env,
                            &dbus_env,
                            "gsettings",
                            "set",
                            "org.gnome.shell",
                            "disable-user-extensions",
                            "false",
                        ],
                    ) {
                        ctx.ok(&format!(
                            "Đã bật lại toàn bộ tiện ích giao diện Typhon cho {}",
                            user_rec.name
                        ));
                    } else {
                        ctx.bad(&format!("bật tiện ích giao diện cho {}", user_rec.name));
                    }
                }
            }

            let isled_failed = Command::new("runuser")
                .args([
                    "-u",
                    &user_rec.name,
                    "--",
                    "env",
                    &xdg_env,
                    "systemctl",
                    "--user",
                    "is-failed",
                    "--quiet",
                    "isled.service",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);

            if isled_failed {
                desk_problem = true;
                ctx.problem(format!(
                    "Dịch vụ Dynamic Island (isled.service) của {} đang bị lỗi",
                    user_rec.name
                ));
                if ctx.mode != RunMode::Check {
                    if ctx.run_logged_cmd(
                        "runuser",
                        &[
                            "-u",
                            &user_rec.name,
                            "--",
                            "env",
                            &xdg_env,
                            "systemctl",
                            "--user",
                            "restart",
                            "isled.service",
                        ],
                    ) {
                        ctx.ok(&format!(
                            "Đã khởi động lại Dynamic Island (isled.service) cho {}",
                            user_rec.name
                        ));
                    } else {
                        ctx.bad("khởi động lại isled.service");
                    }
                }
            } else if ctx.action == Action::Desktop && ctx.mode != RunMode::Check {
                let _ = ctx.run_logged_cmd(
                    "runuser",
                    &[
                        "-u",
                        &user_rec.name,
                        "--",
                        "env",
                        &xdg_env,
                        "systemctl",
                        "--user",
                        "try-restart",
                        "isled.service",
                        "airdrop-byhand.service",
                    ],
                );
            }
        }
    }

    if !desk_problem {
        ctx.info_ok(
            "Giao diện Desktop (GDM3, GNOME Shell, Wayland/Xorg, dconf, schemas, Dynamic Island) hoàn toàn ổn định",
        );
    }
}

fn find_saved_extension_backup(backups_dir: &Path, base_rel: &str, name: &str) -> Option<PathBuf> {
    let base_trimmed = base_rel.trim_start_matches('/');
    for b in list_backup_dirs_sorted_desc(backups_dir) {
        for cand in [b.join(name), b.join(base_trimmed).join(name)] {
            if file_non_empty(&cand.join("extension.js")) && cand.join("metadata.json").is_file() {
                if let Ok(raw) = fs::read_to_string(cand.join("metadata.json")) {
                    if is_valid_json(&raw) {
                        return Some(cand);
                    }
                }
            }
        }
    }
    None
}

fn file_non_empty(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false)
}

fn dir_has_newer_file(dir: &Path, reference: &Path) -> bool {
    let Ok(ref_mtime) = fs::metadata(reference).and_then(|m| m.modified()) else {
        return true;
    };
    fn walk_newer(d: &Path, ref_mtime: SystemTime) -> bool {
        let Ok(entries) = fs::read_dir(d) else {
            return false;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if walk_newer(&p, ref_mtime) {
                    return true;
                }
            } else if p.is_file() {
                if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                    if m > ref_mtime {
                        return true;
                    }
                }
            }
        }
        false
    }
    walk_newer(dir, ref_mtime)
}

fn list_files_with_suffix(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file() && e.file_name().to_string_lossy().ends_with(suffix) {
            out.push(p);
        }
    }
    out
}

pub fn cmdline_has_typhon_flag(cmdline: &str, flag: &str) -> bool {
    cmdline.split_whitespace().any(|tok| {
        tok == flag || tok.strip_prefix(flag).map(|r| r.starts_with('=')).unwrap_or(false)
    })
}

// ══════════════════════════════════════════════════════════════════════════════
// MÔ-ĐUN 5: MẠNG, WI-FI, NETWORKMANAGER & PHÂN GIẢI TÊN MIỀN DNS
// ══════════════════════════════════════════════════════════════════════════════
pub fn check_and_repair_network(ctx: &mut RepairContext) {
    let mut net_problem = false;
    let has_systemctl = which("systemctl").is_some();

    // 5.1. Kiểm tra NetworkManager & systemd-resolved
    if ctx.root.is_empty() && has_systemctl {
        for svc in ["NetworkManager.service", "systemd-resolved.service"] {
            let unit1 = format!("/lib/systemd/system/{svc}");
            let unit2 = format!("/usr/lib/systemd/system/{svc}");
            if Path::new(&unit1).is_file() || Path::new(&unit2).is_file() {
                if !systemctl_quiet(&["is-enabled", svc]) {
                    net_problem = true;
                    ctx.problem(format!(
                        "Dịch vụ mạng {svc} chưa được bật tự động khi khởi động"
                    ));
                    if ctx.is_real_host() {
                        let desc = format!("Mở khóa và bật dịch vụ {svc}");
                        if ctx.mode == RunMode::Check {
                            println!(
                                "    {}(Chế độ kiểm tra — chạy sửa lỗi để tự khắc phục: {}){}",
                                ctx.palette.dim, desc, ctx.palette.reset
                            );
                        } else {
                            let _ = ctx.run_logged_cmd("systemctl", &["unmask", svc]);
                            if ctx.run_logged_cmd("systemctl", &["enable", "--now", svc]) {
                                ctx.ok(&desc);
                            } else {
                                ctx.bad(&desc);
                            }
                        }
                    }
                } else if !systemctl_quiet(&["is-active", "--quiet", svc]) {
                    net_problem = true;
                    ctx.problem(format!("Dịch vụ mạng {svc} hiện đang bị dừng"));
                    if ctx.is_real_host() {
                        ctx.attempt_cmd(
                            &format!("Khởi động lại dịch vụ {svc}"),
                            "systemctl",
                            &["restart", svc],
                        );
                    }
                }
            }
        }
    }

    // 5.2. Kiểm tra /etc/resolv.conf
    let resolv = ctx.path("/etc/resolv.conf");
    let resolv_valid = resolv.exists()
        && fs::read_to_string(&resolv)
            .map(|c| has_valid_nameserver(&c))
            .unwrap_or(false);

    if !resolv_valid {
        net_problem = true;
        ctx.problem("Tệp phân giải tên miền /etc/resolv.conf bị đứt liên kết hoặc thiếu máy chủ DNS");
        if ctx.mode != RunMode::Check && ctx.can_write_target() {
            ctx.backup(&resolv);
            if let Some(parent) = resolv.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::remove_file(&resolv);
            if ctx.root.is_empty() && Path::new("/run/systemd/resolve/stub-resolv.conf").is_file() {
                if std::os::unix::fs::symlink(
                    "../run/systemd/resolve/stub-resolv.conf",
                    &resolv,
                )
                .is_ok()
                {
                    ctx.ok("Đã nối lại /etc/resolv.conf về systemd-resolved (stub-resolv.conf)");
                } else {
                    ctx.bad("tạo liên kết /etc/resolv.conf");
                }
            } else if ctx.root.is_empty() && Path::new("/run/systemd/resolve/resolv.conf").is_file()
            {
                if std::os::unix::fs::symlink("../run/systemd/resolve/resolv.conf", &resolv).is_ok()
                {
                    ctx.ok("Đã nối lại /etc/resolv.conf về systemd-resolved");
                } else {
                    ctx.bad("tạo liên kết /etc/resolv.conf");
                }
            } else if fs::write(&resolv, "nameserver 1.1.1.1\nnameserver 8.8.8.8\n").is_ok() {
                ctx.ok("Đã tạo cấu hình máy chủ DNS dự phòng an toàn (1.1.1.1 / 8.8.8.8)");
            } else {
                ctx.bad("ghi /etc/resolv.conf");
            }
        }
    }

    // 5.3. Kiểm tra công tắc phần mềm của NetworkManager
    if ctx.root.is_empty() && which("nmcli").is_some() {
        let nm_state = Command::new("nmcli")
            .arg("networking")
            .env("LC_ALL", "C")
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        if nm_state == "disabled" {
            net_problem = true;
            ctx.problem("Kết nối mạng đang bị tắt ở mức phần mềm (nmcli networking disabled)");
            if ctx.is_real_host() {
                ctx.attempt_cmd(
                    "Bật lại kết nối mạng trong NetworkManager",
                    "nmcli",
                    &["networking", "on"],
                );
            }
        }
    }

    if ctx.action == Action::Network && ctx.mode != RunMode::Check && ctx.is_real_host() {
        let _ = ctx.run_logged_cmd(
            "systemctl",
            &["restart", "systemd-resolved", "NetworkManager"],
        );
        if which("resolvectl").is_some() {
            let _ = ctx.run_logged_cmd("resolvectl", &["flush-caches"]);
        }
        thread::sleep(Duration::from_secs(2));
        ctx.info_ok(
            "Đã khởi động lại NetworkManager, systemd-resolved và làm sạch bộ nhớ đệm DNS",
        );
    } else if net_problem
        && ctx.mode != RunMode::Check
        && ctx.is_real_host()
        && which("resolvectl").is_some()
    {
        let _ = ctx.run_logged_cmd("resolvectl", &["flush-caches"]);
    }

    // 5.4. Kiểm tra nhanh trạng thái kết nối thực tế (đọc trực tiếp /proc/net/route cực nhanh)
    if ctx.root.is_empty() {
        if has_default_route() {
            if dns_resolves_with_timeout("archive.ubuntu.com", Duration::from_secs(3)) {
                if !net_problem {
                    ctx.info_ok("Mạng Internet và phân giải tên miền DNS hoạt động thông suốt");
                }
            } else {
                ctx.info_note(
                    "Đã có cổng mạng nội bộ (gateway), nhưng chưa phân giải được tên miền ngoài Internet",
                );
            }
        } else if !net_problem {
            ctx.info_ok(
                "Dịch vụ NetworkManager & cấu hình DNS sẵn sàng (hiện máy chưa kết nối Wi-Fi/dây mạng)",
            );
        }
    } else if !net_problem {
        ctx.info_ok("Cấu hình mạng và phân giải tên miền DNS (/etc/resolv.conf) hợp lệ");
    }
}

pub fn has_valid_nameserver(content: &str) -> bool {
    content.lines().any(|line| {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("nameserver") {
            let mut parts = rest.split_whitespace();
            // Need whitespace right after "nameserver" and a non-comment address
            let starts_ws = rest.chars().next().map(|c| c.is_whitespace()).unwrap_or(false);
            if starts_ws {
                if let Some(addr) = parts.next() {
                    return !addr.starts_with('#');
                }
            }
        }
        false
    })
}

pub fn has_default_route() -> bool {
    if let Ok(routes) = fs::read_to_string("/proc/net/route") {
        for line in routes.lines().skip(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 && cols[1] == "00000000" {
                return true;
            }
        }
    }
    if which("ip").is_some() {
        if let Ok(out) = Command::new("ip")
            .args(["route", "show", "default"])
            .stderr(Stdio::null())
            .output()
        {
            return String::from_utf8_lossy(&out.stdout).contains("default");
        }
    }
    false
}

fn dns_resolves_with_timeout(host: &str, timeout: Duration) -> bool {
    use std::net::ToSocketAddrs;
    use std::sync::mpsc;

    if which("timeout").is_some() && which("getent").is_some() {
        let secs = timeout.as_secs().max(1).to_string();
        return Command::new("timeout")
            .args([&secs, "getent", "hosts", host])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }

    let target = format!("{host}:80");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let ok = target
            .to_socket_addrs()
            .map(|mut it| it.next().is_some())
            .unwrap_or(false);
        let _ = tx.send(ok);
    });
    rx.recv_timeout(timeout).unwrap_or(false)
}

// ══════════════════════════════════════════════════════════════════════════════
// MÔ-ĐUN 6: KHỞI ĐỘNG, /etc/fstab, INITRAMFS & MENU CỨU HỘ GRUB
// ══════════════════════════════════════════════════════════════════════════════
pub fn check_and_repair_boot(ctx: &mut RepairContext) {
    let mut boot_problem = false;

    // 6.1. Kiểm tra /etc/fstab: cú pháp và các ổ phụ tháo rời thiếu nofail
    let fstab = ctx.path("/etc/fstab");
    if fstab.is_file() {
        let raw = fs::read_to_string(&fstab).unwrap_or_default();
        let bad_lines = find_fstab_syntax_errors(&raw);
        if !bad_lines.is_empty() {
            boot_problem = true;
            let joined = bad_lines.join(" ");
            ctx.problem(format!(
                "Tệp /etc/fstab có dòng sai cú pháp (thiếu cột cấu hình): {joined} "
            ));
            if ctx.mode != RunMode::Check && ctx.can_write_target() {
                ctx.backup(&fstab);
                let fixed_content = comment_out_bad_fstab_lines(&raw);
                if atomic_overwrite_keep_perms(&fstab, &fixed_content).is_ok() {
                    ctx.ok("Đã vô hiệu hóa an toàn dòng sai cú pháp trong /etc/fstab");
                } else {
                    ctx.bad("sửa cú pháp /etc/fstab");
                }
            }
        }

        if ctx.is_root && which("blkid").is_some() {
            let current_raw = fs::read_to_string(&fstab).unwrap_or_default();
            let missing_specs = find_missing_fstab_devices(&current_raw, &ctx.root);
            for spec in missing_specs {
                boot_problem = true;
                ctx.problem(format!(
                    "Trong /etc/fstab có ổ đĩa {spec} không còn gắn vào máy nhưng thiếu tùy chọn nofail (gây kẹt lúc khởi động)"
                ));
                if ctx.mode != RunMode::Check {
                    ctx.backup(&fstab);
                    let latest = fs::read_to_string(&fstab).unwrap_or_default();
                    let updated = add_nofail_to_fstab_spec(&latest, &spec);
                    if !updated.is_empty() && atomic_overwrite_keep_perms(&fstab, &updated).is_ok()
                    {
                        ctx.ok(&format!(
                            "Đã thêm tùy chọn an toàn nofail cho {spec} trong /etc/fstab"
                        ));
                    } else {
                        ctx.bad("thêm nofail vào /etc/fstab");
                    }
                }
            }
        }
    }

    // 6.2. Kiểm tra Kernel image, initramfs & symlink /boot/vmlinuz + /boot/initrd.img
    if ctx.root.is_empty() && Path::new("/lib/modules").is_dir() {
        if let Some(kver) = latest_kernel_version(Path::new("/lib/modules")) {
            let vmlinuz_k = PathBuf::from(format!("/boot/vmlinuz-{kver}"));
            let initrd_k = PathBuf::from(format!("/boot/initrd.img-{kver}"));

            if vmlinuz_k.is_file() && !file_non_empty(&initrd_k) {
                boot_problem = true;
                ctx.problem(format!(
                    "Thiếu tệp khởi động initramfs cho nhân Linux mới nhất ({kver})"
                ));
                if ctx.is_real_host() && which("update-initramfs").is_some() {
                    ctx.attempt_cmd(
                        &format!("Tạo lại initramfs cho nhân {kver}"),
                        "update-initramfs",
                        &["-c", "-k", &kver],
                    );
                }
            }

            if vmlinuz_k.is_file() && !Path::new("/boot/vmlinuz").exists() {
                boot_problem = true;
                ctx.problem("Thiếu liên kết /boot/vmlinuz trỏ tới nhân hệ điều hành mới nhất");
                if ctx.is_real_host() {
                    let target = format!("vmlinuz-{kver}");
                    ctx.attempt_cmd(
                        "Khôi phục liên kết /boot/vmlinuz",
                        "ln",
                        &["-sfn", &target, "/boot/vmlinuz"],
                    );
                }
            }

            if file_non_empty(&initrd_k) && !Path::new("/boot/initrd.img").exists() {
                boot_problem = true;
                ctx.problem("Thiếu liên kết /boot/initrd.img trỏ tới initramfs mới nhất");
                if ctx.is_real_host() {
                    let target = format!("initrd.img-{kver}");
                    ctx.attempt_cmd(
                        "Khôi phục liên kết /boot/initrd.img",
                        "ln",
                        &["-sfn", &target, "/boot/initrd.img"],
                    );
                }
            }
        }
    }

    // 6.3. Kiểm tra /etc/grub.d/42_typhon, typhon-boot-repair.service và /boot/grub/grub.cfg
    let grub_42 = ctx.path("/etc/grub.d/42_typhon");
    if grub_42.is_file() && !is_mode_executable(&grub_42) {
        boot_problem = true;
        ctx.problem("Tệp cấu hình menu cứu hộ /etc/grub.d/42_typhon bị mất quyền thực thi");
        if ctx.can_write_target() {
            if ctx.mode == RunMode::Check {
                println!(
                    "    {}(Chế độ kiểm tra — chạy sửa lỗi để tự khắc phục: Bật quyền thực thi cho /etc/grub.d/42_typhon){}",
                    ctx.palette.dim, ctx.palette.reset
                );
            } else if fs::set_permissions(&grub_42, fs::Permissions::from_mode(0o755)).is_ok() {
                ctx.ok("Bật quyền thực thi cho /etc/grub.d/42_typhon");
            } else {
                ctx.bad("Bật quyền thực thi cho /etc/grub.d/42_typhon");
            }
        }
    }

    if ctx.root.is_empty()
        && which("systemctl").is_some()
        && Path::new("/etc/systemd/system/typhon-boot-repair.service").is_file()
        && !systemctl_quiet(&["is-enabled", "typhon-boot-repair.service"])
    {
        boot_problem = true;
        ctx.problem("Dịch vụ cứu hộ khởi động typhon-boot-repair.service chưa được kích hoạt");
        if ctx.is_real_host() {
            ctx.attempt_cmd(
                "Kích hoạt dịch vụ typhon-boot-repair.service",
                "systemctl",
                &["enable", "typhon-boot-repair.service"],
            );
        }
    }

    let grub_cfg = Path::new("/boot/grub/grub.cfg");
    if ctx.root.is_empty() && which("update-grub").is_some() && Path::new("/boot/grub").is_dir() {
        let readable = fs::File::open(grub_cfg).is_ok();
        if !ctx.is_root && grub_cfg.exists() && !readable {
            if !is_mode_executable(Path::new("/etc/grub.d/42_typhon")) {
                boot_problem = true;
                ctx.problem("Chưa cài đặt tập lệnh menu cứu hộ /etc/grub.d/42_typhon");
            } else {
                ctx.info_note(
                    "Bỏ qua đọc nội dung /boot/grub/grub.cfg (cần quyền root; /etc/grub.d/42_typhon đã sẵn sàng)",
                );
            }
        } else {
            let cfg_text = fs::read_to_string(grub_cfg).unwrap_or_default();
            let has_typhon_entries = !cfg_text.is_empty()
                && cfg_text.contains("typhon-repair")
                && cfg_text.contains("Typhon Help");
            if !has_typhon_entries {
                boot_problem = true;
                ctx.problem(
                    "Menu khởi động GRUB thiếu hoặc chưa cập nhật mục cứu hộ 1 chạm Typhon Help",
                );
                if ctx.is_real_host() {
                    ctx.attempt_cmd(
                        "Cập nhật lại menu khởi động GRUB (update-grub)",
                        "update-grub",
                        &[],
                    );
                }
            } else if ctx.action == Action::Boot && ctx.mode != RunMode::Check && ctx.is_real_host()
            {
                let _ = ctx.run_logged_cmd("update-grub", &[]);
                ctx.info_ok("Đã làm mới lại cấu hình menu GRUB (/boot/grub/grub.cfg)");
            }
        }
    }

    if !boot_problem {
        ctx.info_ok(
            "Cấu hình khởi động (/etc/fstab, kernel, initramfs và menu GRUB 1 chạm) sẵn sàng 100%",
        );
    }
}

pub fn find_fstab_syntax_errors(content: &str) -> Vec<String> {
    let mut bad = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.split_whitespace().count() < 4 {
            bad.push(format!("{}:{}", idx + 1, line));
        }
    }
    bad
}

pub fn comment_out_bad_fstab_lines(content: &str) -> String {
    let mut out = String::with_capacity(content.len() + 64);
    for line in content.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty()
            && !trimmed.starts_with('#')
            && trimmed.split_whitespace().count() < 4
        {
            out.push_str("# [Typhon Help vô hiệu hóa dòng lỗi] ");
            out.push_str(line);
            out.push('\n');
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

pub fn add_nofail_to_fstab_spec(content: &str, target_spec: &str) -> String {
    let mut out = String::with_capacity(content.len() + 32);
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let mut cols: Vec<String> = trimmed.split_whitespace().map(ToString::to_string).collect();
        if cols.len() >= 4 && cols[0] == target_spec && !cols[3].split(',').any(|o| o == "nofail") {
            cols[3].push_str(",nofail");
            out.push_str(&cols.join(" "));
            out.push('\n');
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn find_missing_fstab_devices(content: &str, root: &str) -> Vec<String> {
    let mut missing = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() < 4 {
            continue;
        }
        let (spec, mp, fstype, opts) = (cols[0], cols[1], cols[2], cols[3]);
        if matches!(mp, "/" | "/boot" | "/boot/efi") {
            continue;
        }
        if fstype == "swap" {
            let swap_file = if root.is_empty() {
                PathBuf::from(spec)
            } else {
                PathBuf::from(format!("{root}{spec}"))
            };
            if swap_file.is_file() {
                continue;
            }
        }
        if opts.split(',').any(|o| o == "nofail" || o == "noauto") {
            continue;
        }

        let dev_ok = if let Some(uuid) = spec.strip_prefix("UUID=") {
            blkid_exists("-U", uuid)
        } else if let Some(partuuid) = spec.strip_prefix("PARTUUID=") {
            Path::new("/dev/disk/by-partuuid").join(partuuid).exists()
        } else if let Some(label) = spec.strip_prefix("LABEL=") {
            blkid_exists("-L", label)
        } else if spec.starts_with("/dev/") {
            !root.is_empty() || Path::new(spec).exists()
        } else {
            true
        };

        if !dev_ok && !missing.iter().any(|x| x == spec) {
            missing.push(spec.to_string());
        }
    }
    missing
}

fn blkid_exists(flag: &str, val: &str) -> bool {
    Command::new("blkid")
        .args([flag, val])
        .stderr(Stdio::null())
        .output()
        .map(|o| !String::from_utf8_lossy(&o.stdout).trim().is_empty())
        .unwrap_or(true)
}

fn latest_kernel_version(modules_dir: &Path) -> Option<String> {
    let entries = fs::read_dir(modules_dir).ok()?;
    let mut versions: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    versions.sort_by(|a, b| version_cmp(a, b));
    versions.pop()
}

fn is_mode_executable(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
        .unwrap_or(false)
}

fn atomic_overwrite_keep_perms(path: &Path, new_content: &str) -> std::io::Result<()> {
    let perms = fs::metadata(path).ok().map(|m| m.permissions());
    let tmp = path.with_extension("typhon-tmp");
    fs::write(&tmp, new_content)?;
    if let Some(p) = perms {
        let _ = fs::set_permissions(&tmp, p);
    }
    if fs::rename(&tmp, path).is_err() {
        fs::write(path, new_content)?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}
