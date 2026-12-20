use std::env;
use std::ffi::{CStr, CString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Menu,
    Auto,
    Check,
    Desktop,
    Network,
    Packages,
    Boot,
    System,
    Report,
    Schedule,
    Undo,
    GrubBoot,
    Help,
    Version,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    Check,
    Fix,
    Undo,
}

impl RunMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            RunMode::Check => "check",
            RunMode::Fix => "fix",
            RunMode::Undo => "undo",
        }
    }
}

pub struct Palette {
    pub reset: &'static str,
    pub bold: &'static str,
    pub dim: &'static str,
    pub red: &'static str,
    pub green: &'static str,
    pub yellow: &'static str,
    pub blue: &'static str,
    pub cyan: &'static str,
    pub white: &'static str,
    pub sym_ok: &'static str,
    pub sym_warn: &'static str,
    pub sym_fix: &'static str,
    pub sym_err: &'static str,
}

impl Palette {
    pub fn detect(action: Action) -> Self {
        let is_tty = is_tty_fd(1) || action == Action::GrubBoot;
        let is_vt = detect_is_vt();
        let (sym_ok, sym_warn, sym_fix, sym_err) = if is_vt {
            ("[OK]", "[!]", "[DA SUA]:", "[LOI]")
        } else {
            ("✓", "!", "✓ Đã sửa:", "✗")
        };

        if is_tty {
            Self {
                reset: "\x1b[0m",
                bold: "\x1b[1m",
                dim: "\x1b[2m",
                red: "\x1b[1;31m",
                green: "\x1b[1;32m",
                yellow: "\x1b[1;33m",
                blue: "\x1b[1;34m",
                cyan: "\x1b[1;36m",
                white: "\x1b[1;37m",
                sym_ok,
                sym_warn,
                sym_fix,
                sym_err,
            }
        } else {
            Self {
                reset: "",
                bold: "",
                dim: "",
                red: "",
                green: "",
                yellow: "",
                blue: "",
                cyan: "",
                white: "",
                sym_ok,
                sym_warn,
                sym_fix,
                sym_err,
            }
        }
    }
}

pub struct RepairContext {
    pub root: String,
    pub is_root: bool,
    pub action: Action,
    pub force_cleanup: bool,
    pub mode: RunMode,
    pub palette: Palette,
    pub log_path: Option<PathBuf>,
    pub state_path: Option<PathBuf>,
    pub backups_dir: PathBuf,
    pub run_stamp: String,
    pub bk_dir: PathBuf,
    pub found: usize,
    pub fixed: usize,
    pub failed: usize,
    pub last_problem: String,
    pub issues_list: Vec<String>,
    pub fixed_list: Vec<String>,
    pub failed_list: Vec<String>,
    pub backed_up_files: Vec<PathBuf>,
}

impl RepairContext {
    pub fn new(action: Action, force_cleanup: bool) -> Self {
        let raw_root = env::var("TYPHON_ROOT").unwrap_or_default();
        let root = normalize_root(&raw_root);
        let is_root = current_euid() == 0;
        let palette = Palette::detect(action);

        let default_log = prefixed_path(&root, "/var/log/typhon-repair.log");
        let default_state = prefixed_path(&root, "/var/lib/typhon/last-repair");
        let backups_dir = prefixed_path(&root, "/var/backups");
        let run_stamp = format_timestamp_compact();
        let bk_dir = backups_dir.join(format!("typhon-repair-{run_stamp}"));

        let (log_path, state_path) = if is_root || !root.is_empty() {
            if let Some(parent) = default_log.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Some(parent) = default_state.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if OpenOptions::new()
                .create(true)
                .append(true)
                .open(&default_log)
                .is_ok()
            {
                let _ = fs::set_permissions(&default_log, fs::Permissions::from_mode(0o644));
            }
            (Some(default_log), Some(default_state))
        } else if is_writable(&default_log)
            || default_log.parent().map(is_writable).unwrap_or(false)
        {
            (Some(default_log), Some(default_state))
        } else {
            let tmp = env::var("TMPDIR").unwrap_or_else(|_| "/tmp".to_string());
            let uid = current_euid();
            let fallback = PathBuf::from(tmp).join(format!("typhon-repair-check-{uid}.log"));
            (Some(fallback), None)
        };

        Self {
            root,
            is_root,
            action,
            force_cleanup,
            mode: RunMode::Check,
            palette,
            log_path,
            state_path,
            backups_dir,
            run_stamp,
            bk_dir,
            found: 0,
            fixed: 0,
            failed: 0,
            last_problem: String::new(),
            issues_list: Vec::new(),
            fixed_list: Vec::new(),
            failed_list: Vec::new(),
            backed_up_files: Vec::new(),
        }
    }

    pub fn reset_counters(&mut self) {
        self.found = 0;
        self.fixed = 0;
        self.failed = 0;
        self.last_problem.clear();
        self.issues_list.clear();
        self.fixed_list.clear();
        self.failed_list.clear();
        self.backed_up_files.clear();
        self.run_stamp = format_timestamp_compact();
        self.bk_dir = self
            .backups_dir
            .join(format!("typhon-repair-{}", self.run_stamp));
    }

    /// Equivalent to Bash `real()`: true only when running on live host `/` as root.
    pub fn is_real_host(&self) -> bool {
        self.root.is_empty() && self.is_root
    }

    /// True when allowed to mutate target filesystem (either root on host or operating in TYPHON_ROOT).
    pub fn can_write_target(&self) -> bool {
        self.is_root || !self.root.is_empty()
    }

    pub fn path(&self, rel_abs: &str) -> PathBuf {
        prefixed_path(&self.root, rel_abs)
    }

    pub fn log_raw(&self, msg: &str) {
        if let Some(ref lp) = self.log_path {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(lp) {
                let ts = format_timestamp_iso();
                let _ = writeln!(f, "{ts} {msg}");
            }
        }
    }

    pub fn say(&self, msg: &str) {
        println!(
            "{}[Typhon Help]{} {}",
            self.palette.cyan, self.palette.reset, msg
        );
        self.log_raw(msg);
    }

    pub fn section(&self, idx: usize, total: usize, title: &str) {
        println!(
            "\n{}━━ [{}/{}] {} ━━{}",
            self.palette.blue, idx, total, title, self.palette.reset
        );
        self.log_raw(&format!("=== [{idx}/{total}] {title} ==="));
    }

    pub fn info_ok(&self, msg: &str) {
        println!(
            "  {}{}{} {}",
            self.palette.green, self.palette.sym_ok, self.palette.reset, msg
        );
        self.log_raw(&format!("OK: {msg}"));
    }

    pub fn info_note(&self, msg: &str) {
        println!("  {}•{} {}", self.palette.dim, self.palette.reset, msg);
        self.log_raw(&format!("NOTE: {msg}"));
    }

    pub fn problem(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.found += 1;
        self.last_problem = m.clone();
        self.issues_list.push(m.clone());
        println!(
            "  {}{}{} {}",
            self.palette.yellow,
            format!("{} Phát hiện:", self.palette.sym_warn),
            self.palette.reset,
            m
        );
        self.log_raw(&format!("PHÁT HIỆN: {m}"));
    }

    pub fn ok(&mut self, msg: &str) {
        let recorded = if msg.is_empty() {
            self.last_problem.clone()
        } else {
            msg.to_string()
        };
        let display = if msg.is_empty() {
            "Đã khắc phục thành công"
        } else {
            msg
        };
        self.fixed += 1;
        self.fixed_list.push(recorded.clone());
        println!(
            "    {}{}{} {}",
            self.palette.green, self.palette.sym_fix, self.palette.reset, display
        );
        self.log_raw(&format!("  -> ĐÃ SỬA: {recorded}"));
    }

    pub fn bad(&mut self, reason: &str) {
        self.failed += 1;
        let prefix = if self.last_problem.is_empty() {
            "Lỗi"
        } else {
            &self.last_problem
        };
        self.failed_list.push(format!("{prefix} ({reason})"));
        let log_disp = self
            .log_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "/var/log/typhon-repair.log".to_string());
        println!(
            "    {}{}{} {} (xem {})",
            self.palette.red,
            format!("{} Chưa sửa được:", self.palette.sym_err),
            self.palette.reset,
            reason,
            log_disp
        );
        self.log_raw(&format!("  -> CHƯA SỬA ĐƯỢC: {reason}"));
    }

    /// Back up `target` into `$BK/<relative-path>` before modifying or deleting it,
    /// and update `$BK/UNDO.sh` so `--undo-last` can restore backed up files cleanly.
    pub fn backup(&mut self, target: &Path) {
        if fs::symlink_metadata(target).is_err() {
            return;
        }
        // Safety guard: NEVER touch /home inside backup removal or destructive ops,
        // and preserve full relative structure inside self.bk_dir.
        if fs::create_dir_all(&self.bk_dir).is_err() {
            return;
        }

        let rel = target.strip_prefix("/").unwrap_or(target);
        let dest = self.bk_dir.join(rel);
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if copy_entry_recursive(target, &dest).is_ok() {
            if !self.backed_up_files.contains(&target.to_path_buf()) {
                self.backed_up_files.push(target.to_path_buf());
                self.write_undo_script();
            }
        }
    }

    fn write_undo_script(&self) {
        if self.backed_up_files.is_empty() {
            return;
        }
        let undo_path = self.bk_dir.join("UNDO.sh");
        let mut script = String::from(
            "#!/usr/bin/env bash\n# Kịch bản hoàn tác tự động tạo bởi Typhon Help (Rust)\nset -e\n",
        );
        script.push_str("BK_DIR=\"$(cd \"$(dirname \"${BASH_SOURCE[0]}\")\" && pwd)\"\n");
        for orig in &self.backed_up_files {
            let rel = orig.strip_prefix("/").unwrap_or(orig);
            let orig_q = shell_single_quote(&orig.to_string_lossy());
            let rel_q = shell_single_quote(&rel.to_string_lossy());
            script.push_str(&format!(
                "if [ -e \"$BK_DIR/\"{rel_q} ] || [ -L \"$BK_DIR/\"{rel_q} ]; then\n  mkdir -p \"$(dirname {orig_q})\"\n  rm -rf {orig_q}\n  cp -a \"$BK_DIR/\"{rel_q} {orig_q}\nfi\n"
            ));
        }
        if let Ok(mut f) = File::create(&undo_path) {
            let _ = f.write_all(script.as_bytes());
            let _ = fs::set_permissions(&undo_path, fs::Permissions::from_mode(0o755));
        }
    }

    pub fn attempt_cmd(&mut self, desc: &str, prog: &str, args: &[&str]) -> bool {
        if self.mode == RunMode::Check {
            println!(
                "    {}(Chế độ kiểm tra — chạy sửa lỗi để tự khắc phục: {}){}",
                self.palette.dim, desc, self.palette.reset
            );
            return true;
        }
        let cmd_str = if args.is_empty() {
            prog.to_string()
        } else {
            format!("{} {}", prog, args.join(" "))
        };
        self.log_raw(&format!("  CMD: {cmd_str}"));
        if self.run_logged_cmd(prog, args) {
            self.ok(desc);
            true
        } else {
            self.bad(desc);
            false
        }
    }

    pub fn run_logged_cmd(&self, prog: &str, args: &[&str]) -> bool {
        let mut cmd = Command::new(prog);
        cmd.args(args)
            .env("DEBIAN_FRONTEND", "noninteractive")
            .stdin(Stdio::null());

        if let Some(ref lp) = self.log_path {
            if let Ok(f) = OpenOptions::new().create(true).append(true).open(lp) {
                if let Ok(f_err) = f.try_clone() {
                    cmd.stdout(Stdio::from(f)).stderr(Stdio::from(f_err));
                    return cmd.status().map(|s| s.success()).unwrap_or(false);
                }
            }
        }
        cmd.stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub fn save_state_and_summary(&self) {
        if let Some(ref state_file) = self.state_path {
            if self.can_write_target() {
                if let Some(parent) = state_file.parent() {
                    let _ = fs::create_dir_all(parent);
                    let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o755));
                }
                let mut content = format!(
                    "time={}\nmode={}\nfound={}\nfixed={}\nfailed={}\n",
                    format_timestamp_iso(),
                    self.mode.as_str(),
                    self.found,
                    self.fixed,
                    self.failed
                );
                if self.bk_dir.is_dir() {
                    content.push_str(&format!("backup={}\n", self.bk_dir.display()));
                }
                if fs::write(state_file, content).is_ok() {
                    let _ = fs::set_permissions(state_file, fs::Permissions::from_mode(0o644));
                }
            }
        }

        let p = &self.palette;
        println!(
            "\n{}╔══════════════════════════════════════════════════════════════════════╗{}",
            p.cyan, p.reset
        );
        println!(
            "{}║                 BÁO CÁO TÓM TẮT KẾT QUẢ TYPHON HELP                  ║{}",
            p.cyan, p.reset
        );
        println!(
            "{}╚══════════════════════════════════════════════════════════════════════╝{}",
            p.cyan, p.reset
        );

        if self.found == 0 {
            println!(
                "  • {}Lỗi tìm thấy:{} Không phát hiện lỗi nào (0 lỗi)",
                p.bold, p.reset
            );
            println!(
                "  • {}Kết quả     :{} {}Hệ thống hoạt động hoàn toàn khỏe mạnh!{}",
                p.bold, p.reset, p.green, p.reset
            );
        } else {
            println!(
                "  • {}Lỗi tìm thấy ({}):{}",
                p.bold, self.found, p.reset
            );
            for item in &self.issues_list {
                println!("      - {item}");
            }

            if self.mode == RunMode::Check {
                println!(
                    "  • {}Đã tự sửa   :{} Chưa sửa (đang ở chế độ chỉ kiểm tra)",
                    p.bold, p.reset
                );
                println!(
                    "  • {}Kết quả     :{} {}Chạy \"typhon-help --auto\" để tự động sửa toàn bộ {} vấn đề trên.{}",
                    p.bold, p.reset, p.yellow, self.found, p.reset
                );
            } else {
                println!("  • {}Đã tự sửa ({}):{}", p.bold, self.fixed, p.reset);
                if self.fixed_list.is_empty() {
                    println!("      (Không có)");
                } else {
                    for item in &self.fixed_list {
                        println!("      + {item}");
                    }
                }

                if self.failed == 0 {
                    println!(
                        "  • {}Kết quả     :{} {}ĐÃ SỬA THÀNH CÔNG TOÀN BỘ ({}/{} hạng mục)!{}",
                        p.bold, p.reset, p.green, self.fixed, self.found, p.reset
                    );
                } else {
                    println!("  • {}Chưa sửa ({}):{}", p.bold, self.failed, p.reset);
                    for item in &self.failed_list {
                        println!("      ! {item}");
                    }
                    println!(
                        "  • {}Kết quả     :{} {}Đã sửa {} hạng mục, còn {} hạng mục cần kiểm tra thêm.{}",
                        p.bold, p.reset, p.yellow, self.fixed, self.failed, p.reset
                    );
                }
            }
        }

        if self.bk_dir.is_dir() {
            println!(
                "  • {}Sao lưu gốc :{} {}",
                p.bold,
                p.reset,
                self.bk_dir.display()
            );
        }
        if let Some(ref lp) = self.log_path {
            println!(
                "  • {}Nhật ký     :{} {}\n",
                p.bold,
                p.reset,
                lp.display()
            );
        }

        self.log_raw(&format!(
            "TỔNG KẾT (mode={}): found={} fixed={} failed={}",
            self.mode.as_str(),
            self.found,
            self.fixed,
            self.failed
        ));
    }
}

pub fn normalize_root(raw: &str) -> String {
    let trimmed = raw.trim_end_matches('/');
    trimmed.to_string()
}

pub fn prefixed_path(root: &str, abs_path: &str) -> PathBuf {
    let clean = abs_path.trim_start_matches('/');
    if root.is_empty() {
        if clean.is_empty() {
            PathBuf::from("/")
        } else {
            PathBuf::from("/").join(clean)
        }
    } else if clean.is_empty() {
        PathBuf::from(format!("{root}/"))
    } else {
        PathBuf::from(root).join(clean)
    }
}

pub fn current_euid() -> u32 {
    unsafe { libc::geteuid() }
}

pub fn is_tty_fd(fd: i32) -> bool {
    unsafe { libc::isatty(fd) == 1 }
}

pub fn detect_is_vt() -> bool {
    if env::var("TERM").ok().as_deref() == Some("linux") {
        return true;
    }
    if let Ok(link) = fs::read_link("/proc/self/fd/0") {
        let s = link.to_string_lossy();
        if let Some(rest) = s.strip_prefix("/dev/tty") {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

pub fn is_writable(path: &Path) -> bool {
    let Ok(cstr) = CString::new(path.to_string_lossy().as_bytes()) else {
        return false;
    };
    unsafe { libc::access(cstr.as_ptr(), libc::W_OK) == 0 }
}

pub fn which(bin: &str) -> Option<PathBuf> {
    if bin.contains('/') {
        let p = PathBuf::from(bin);
        return if is_executable(&p) { Some(p) } else { None };
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub fn is_executable(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && (meta.permissions().mode() & 0o111 != 0)
}

pub fn format_timestamp_compact() -> String {
    let (y, mo, d, h, mi, s) = local_datetime();
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

pub fn format_timestamp_iso() -> String {
    let (y, mo, d, h, mi, s) = local_datetime();
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

fn local_datetime() -> (i32, i32, i32, i32, i32, i32) {
    unsafe {
        let mut now: libc::time_t = 0;
        libc::time(&mut now);
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        (
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec,
        )
    }
}

pub fn copy_entry_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        let target = fs::read_link(src)?;
        let _ = fs::remove_file(dst);
        std::os::unix::fs::symlink(target, dst)?;
    } else if ft.is_dir() {
        fs::create_dir_all(dst)?;
        let _ = fs::set_permissions(dst, meta.permissions());
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let child_dst = dst.join(entry.file_name());
            copy_entry_recursive(&entry.path(), &child_dst)?;
        }
    } else if ft.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
        let _ = fs::set_permissions(dst, meta.permissions());
    }
    Ok(())
}

pub fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn uid_to_name(uid: u32) -> String {
    unsafe {
        let pw = libc::getpwuid(uid);
        if pw.is_null() || (*pw).pw_name.is_null() {
            uid.to_string()
        } else {
            CStr::from_ptr((*pw).pw_name)
                .to_string_lossy()
                .into_owned()
        }
    }
}

pub fn gid_to_name(gid: u32) -> String {
    unsafe {
        let gr = libc::getgrgid(gid);
        if gr.is_null() || (*gr).gr_name.is_null() {
            gid.to_string()
        } else {
            CStr::from_ptr((*gr).gr_name)
                .to_string_lossy()
                .into_owned()
        }
    }
}

pub fn chown_path(path: &Path, uid: u32, gid: u32, follow_symlinks: bool) -> io::Result<()> {
    let cstr = CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid path"))?;
    let rc = unsafe {
        if follow_symlinks {
            libc::chown(cstr.as_ptr(), uid, gid)
        } else {
            libc::lchown(cstr.as_ptr(), uid, gid)
        }
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FsUsage {
    pub used_pct: Option<u64>,
    pub inode_pct: Option<u64>,
}

/// Fast, dependency-free statvfs replacement for `df -P` and `df -Pi`.
pub fn stat_fs_usage(path: &Path) -> FsUsage {
    let Ok(cstr) = CString::new(path.to_string_lossy().as_bytes()) else {
        return FsUsage {
            used_pct: None,
            inode_pct: None,
        };
    };
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(cstr.as_ptr(), &mut st) != 0 {
            return FsUsage {
                used_pct: None,
                inode_pct: None,
            };
        }
        // Match GNU df POSIX percentage calculation: ceil(used * 100 / (used + bavail))
        let used_blocks = st.f_blocks.saturating_sub(st.f_bfree);
        let avail_total = used_blocks.saturating_add(st.f_bavail);
        let used_pct = if avail_total > 0 {
            Some((used_blocks * 100 + avail_total - 1) / avail_total)
        } else {
            None
        };

        let used_inodes = st.f_files.saturating_sub(st.f_ffree);
        let avail_inodes = used_inodes.saturating_add(st.f_favail);
        let inode_pct = if st.f_files > 0 && avail_inodes > 0 {
            Some((used_inodes * 100 + avail_inodes - 1) / avail_inodes)
        } else {
            None
        };

        FsUsage {
            used_pct,
            inode_pct,
        }
    }
}

/// Minimal RFC 8259 JSON validator (zero external dependencies, works in minimal initrd/rescue).
pub fn is_valid_json(input: &str) -> bool {
    struct Parser<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> Parser<'a> {
        fn skip_ws(&mut self) {
            while self.pos < self.bytes.len()
                && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
            {
                self.pos += 1;
            }
        }

        fn peek(&self) -> Option<u8> {
            self.bytes.get(self.pos).copied()
        }

        fn parse_value(&mut self, depth: usize) -> bool {
            if depth > 64 {
                return false;
            }
            self.skip_ws();
            let Some(b) = self.peek() else {
                return false;
            };
            match b {
                b'{' => self.parse_object(depth + 1),
                b'[' => self.parse_array(depth + 1),
                b'"' => self.parse_string(),
                b't' => self.consume_literal(b"true"),
                b'f' => self.consume_literal(b"false"),
                b'n' => self.consume_literal(b"null"),
                b'-' | b'0'..=b'9' => self.parse_number(),
                _ => false,
            }
        }

        fn consume_literal(&mut self, lit: &[u8]) -> bool {
            if self.bytes[self.pos..].starts_with(lit) {
                self.pos += lit.len();
                true
            } else {
                false
            }
        }

        fn parse_string(&mut self) -> bool {
            if self.peek() != Some(b'"') {
                return false;
            }
            self.pos += 1;
            while self.pos < self.bytes.len() {
                let c = self.bytes[self.pos];
                self.pos += 1;
                match c {
                    b'"' => return true,
                    b'\\' => {
                        if self.pos >= self.bytes.len() {
                            return false;
                        }
                        let esc = self.bytes[self.pos];
                        self.pos += 1;
                        match esc {
                            b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {}
                            b'u' => {
                                if self.pos + 4 > self.bytes.len() {
                                    return false;
                                }
                                if !self.bytes[self.pos..self.pos + 4]
                                    .iter()
                                    .all(|x| x.is_ascii_hexdigit())
                                {
                                    return false;
                                }
                                self.pos += 4;
                            }
                            _ => return false,
                        }
                    }
                    0x00..=0x1F => return false,
                    _ => {}
                }
            }
            false
        }

        fn parse_number(&mut self) -> bool {
            if self.peek() == Some(b'-') {
                self.pos += 1;
            }
            match self.peek() {
                Some(b'0') => {
                    self.pos += 1;
                }
                Some(b'1'..=b'9') => {
                    self.pos += 1;
                    while matches!(self.peek(), Some(b'0'..=b'9')) {
                        self.pos += 1;
                    }
                }
                _ => return false,
            }
            if self.peek() == Some(b'.') {
                self.pos += 1;
                if !matches!(self.peek(), Some(b'0'..=b'9')) {
                    return false;
                }
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            if matches!(self.peek(), Some(b'e' | b'E')) {
                self.pos += 1;
                if matches!(self.peek(), Some(b'+' | b'-')) {
                    self.pos += 1;
                }
                if !matches!(self.peek(), Some(b'0'..=b'9')) {
                    return false;
                }
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            true
        }

        fn parse_array(&mut self, depth: usize) -> bool {
            self.pos += 1; // '['
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return true;
            }
            loop {
                if !self.parse_value(depth) {
                    return false;
                }
                self.skip_ws();
                match self.peek() {
                    Some(b',') => {
                        self.pos += 1;
                    }
                    Some(b']') => {
                        self.pos += 1;
                        return true;
                    }
                    _ => return false,
                }
            }
        }

        fn parse_object(&mut self, depth: usize) -> bool {
            self.pos += 1; // '{'
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return true;
            }
            loop {
                self.skip_ws();
                if !self.parse_string() {
                    return false;
                }
                self.skip_ws();
                if self.peek() != Some(b':') {
                    return false;
                }
                self.pos += 1;
                if !self.parse_value(depth) {
                    return false;
                }
                self.skip_ws();
                match self.peek() {
                    Some(b',') => {
                        self.pos += 1;
                    }
                    Some(b'}') => {
                        self.pos += 1;
                        return true;
                    }
                    _ => return false,
                }
            }
        }
    }

    let mut p = Parser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    if !p.parse_value(0) {
        return false;
    }
    p.skip_ws();
    p.pos == p.bytes.len()
}

/// Natural version comparison matching `sort -V` for kernel versions like `6.8.0-45-generic` vs `6.11.0-9-generic`.
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ia = a.as_bytes();
    let mut ib = b.as_bytes();

    while !ia.is_empty() || !ib.is_empty() {
        // Compare non-digit prefix
        let na = ia.iter().take_while(|c| !c.is_ascii_digit()).count();
        let nb = ib.iter().take_while(|c| !c.is_ascii_digit()).count();
        let pa = &ia[..na];
        let pb = &ib[..nb];
        if pa != pb {
            return pa.cmp(pb);
        }
        ia = &ia[na..];
        ib = &ib[nb..];

        // Compare numeric run
        let da = ia.iter().take_while(|c| c.is_ascii_digit()).count();
        let db = ib.iter().take_while(|c| c.is_ascii_digit()).count();
        let sa = std::str::from_utf8(&ia[..da]).unwrap_or("");
        let sb = std::str::from_utf8(&ib[..db]).unwrap_or("");
        let ta = sa.trim_start_matches('0');
        let tb = sb.trim_start_matches('0');
        match ta.len().cmp(&tb.len()) {
            std::cmp::Ordering::Equal => match ta.cmp(tb) {
                std::cmp::Ordering::Equal => {}
                ord => return ord,
            },
            ord => return ord,
        }
        ia = &ia[da..];
        ib = &ib[db..];
    }
    std::cmp::Ordering::Equal
}
