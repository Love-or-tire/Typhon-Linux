//! Typhon Help — Hệ thống tự chẩn đoán & sửa lỗi toàn máy tính Typhon Linux (Rust engine)
//!
//! Thay thế hoàn toàn tập lệnh Bash `core/system/repair/typhon-help` với hiệu năng cao,
//! nhị phân siêu gọn cho môi trường cứu hộ GRUB/TTY, không cần Python hay phụ thuộc nặng,
//! và tuân thủ tuyệt đối nguyên tắc an toàn: sao lưu tự động vào `/var/backups/typhon-repair-*`
//! và KHÔNG BAO GIỜ xóa bất kỳ dữ liệu nào trong `/home`.

mod context;
mod modules;

use context::{
    current_euid, is_tty_fd, normalize_root, stat_fs_usage, which, Action, RepairContext, RunMode,
};
use modules::{
    check_and_repair_boot, check_and_repair_desktop, check_and_repair_disk,
    check_and_repair_network, check_and_repair_packages, check_and_repair_system,
    cmdline_has_typhon_flag, has_default_route, list_backup_dirs_sorted_desc,
    list_systemd_failed_units,
};
use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, PartialEq, Eq)]
pub struct ParsedCli {
    pub action: Action,
    pub force_cleanup: bool,
}

pub fn parse_cli_args<I, S>(args: I) -> Result<ParsedCli, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut action = Action::Menu;
    let mut force_cleanup = false;

    for raw in args {
        let arg = raw.as_ref();
        match arg {
            "--auto" | "--fix" | "--fix-all" => action = Action::Auto,
            "--check" | "-c" => action = Action::Check,
            "--desktop" => action = Action::Desktop,
            "--network" => action = Action::Network,
            "--packages" => {
                action = Action::Packages;
                force_cleanup = true;
            }
            "--boot" => action = Action::Boot,
            "--system" => action = Action::System,
            "--report" | "--log" | "--status" => action = Action::Report,
            "--schedule" => action = Action::Schedule,
            "--undo-last" | "--undo" => action = Action::Undo,
            "--grub-boot" => action = Action::GrubBoot,
            "--help" | "-h" => action = Action::Help,
            "--version" | "-V" | "-v" => action = Action::Version,
            other => return Err(other.to_string()),
        }
    }

    Ok(ParsedCli {
        action,
        force_cleanup,
    })
}

fn show_help() {
    print!(
        "Typhon Help — Công cụ tự chẩn đoán & sửa lỗi toàn máy tính Typhon Linux

Cách sử dụng:
  typhon-help              Mở menu tiếng Việt siêu dễ hiểu (1..9, 0)
  typhon-help --auto       Tự động quét và sửa toàn bộ lỗi toàn máy (1 chạm)
  typhon-help --check      Chỉ quét chẩn đoán nhanh và báo cáo, không thay đổi máy
  typhon-help --desktop    Sửa giao diện & màn hình đen (GDM3, GNOME, tiện ích)
  typhon-help --network    Sửa mạng & DNS (NetworkManager, Wi-Fi, resolv.conf)
  typhon-help --packages   Sửa gói phần mềm & ổ đĩa (gỡ khóa apt/dpkg, dọn bộ đệm)
  typhon-help --boot       Khôi phục GRUB & khởi động (fstab, initramfs, update-grub)
  typhon-help --report     Xem báo cáo lần sửa lỗi gần nhất
  typhon-help --schedule   Đặt lịch tự sửa lỗi ở lần khởi động máy tiếp theo
  typhon-help --undo-last  Hoàn tác thay đổi hệ thống gần nhất từ /var/backups
  typhon-help --grub-boot  Chế độ cứu hộ toàn màn hình TTY khi chọn từ menu GRUB
  typhon-help --version    Hiển thị phiên bản Typhon Help
  typhon-help --help       Hiển thị hướng dẫn sử dụng này

Ghi chú an toàn:
  • Mọi tệp hệ thống chỉnh sửa đều được sao lưu tại /var/backups/typhon-repair-*
  • Không bao giờ xóa dữ liệu cá nhân trong /home
  • Báo cáo chi tiết luôn được lưu tại /var/log/typhon-repair.log
"
    );
}

fn action_to_cli_flag(action: Action, for_pkexec: bool) -> Option<&'static str> {
    match action {
        Action::Menu => {
            if for_pkexec {
                Some("--auto")
            } else {
                None
            }
        }
        Action::Auto => Some("--auto"),
        Action::Check => Some("--check"),
        Action::Desktop => Some("--desktop"),
        Action::Network => Some("--network"),
        Action::Packages => Some("--packages"),
        Action::Boot => Some("--boot"),
        Action::System => Some("--system"),
        Action::Report => Some("--report"),
        Action::Schedule => Some("--schedule"),
        Action::Undo => Some("--undo-last"),
        Action::GrubBoot => Some("--grub-boot"),
        Action::Help => Some("--help"),
        Action::Version => Some("--version"),
    }
}

fn escalate_if_needed(action: Action) -> Result<(), ExitCode> {
    if current_euid() == 0 {
        return Ok(());
    }
    let root = normalize_root(&env::var("TYPHON_ROOT").unwrap_or_default());
    if !root.is_empty() {
        return Ok(());
    }

    let self_path = env::current_exe().unwrap_or_else(|_| "/usr/local/bin/typhon-help".into());

    match action {
        Action::Report | Action::Help | Action::Version => return Ok(()),
        Action::Check => {
            // Nếu sudo đang có sẵn phiên xác thực không cần mật khẩu thì nâng quyền luôn để đọc /etc/sudoers;
            // nếu không thì vẫn cho phép quét chẩn đoán ngay mà không treo chờ nhập mật khẩu.
            if which("sudo").is_some() {
                let cached = Command::new("sudo")
                    .args(["-n", "true"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if cached {
                    let _ = Command::new("sudo")
                        .arg("--")
                        .arg(&self_path)
                        .arg("--check")
                        .exec();
                }
            }
            return Ok(());
        }
        _ => {}
    }

    let has_gui = !env::var("DISPLAY").unwrap_or_default().is_empty()
        || !env::var("WAYLAND_DISPLAY").unwrap_or_default().is_empty();

    if is_tty_fd(0) && is_tty_fd(1) && which("sudo").is_some() {
        println!(
            "\x1b[1;36m[Typhon Help]\x1b[0m Cần quyền quản trị (root) để chẩn đoán và sửa lỗi toàn máy..."
        );
        let mut cmd = Command::new("sudo");
        cmd.arg("--").arg(&self_path);
        if let Some(flag) = action_to_cli_flag(action, false) {
            cmd.arg(flag);
        }
        let err = cmd.exec();
        eprintln!("Typhon Help: không gọi được sudo: {err}");
        Err(ExitCode::from(1))
    } else if has_gui && which("pkexec").is_some() {
        let mut cmd = Command::new("pkexec");
        cmd.arg(&self_path);
        if let Some(flag) = action_to_cli_flag(action, true) {
            cmd.arg(flag);
        }
        let err = cmd.exec();
        eprintln!("Typhon Help: không gọi được pkexec: {err}");
        Err(ExitCode::from(1))
    } else if which("sudo").is_some() {
        let mut cmd = Command::new("sudo");
        cmd.arg("--").arg(&self_path);
        if let Some(flag) = action_to_cli_flag(action, true) {
            cmd.arg(flag);
        }
        let err = cmd.exec();
        eprintln!("Typhon Help: không gọi được sudo: {err}");
        Err(ExitCode::from(1))
    } else {
        eprintln!("Typhon Help: cần chạy với quyền quản trị (root).");
        Err(ExitCode::from(1))
    }
}

fn run_full_pipeline(ctx: &mut RepairContext, mode: RunMode) -> bool {
    ctx.mode = mode;
    ctx.reset_counters();

    if ctx.mode == RunMode::Check {
        ctx.say("Bắt đầu QUÉT CHẨN ĐOÁN TOÀN MÁY (chỉ kiểm tra, không thay đổi hệ thống)...");
    } else {
        ctx.say("Bắt đầu TỰ ĐỘNG CHẨN ĐOÁN & SỬA LỖI TOÀN MÁY (có sao lưu an toàn)...");
    }

    ctx.section(1, 6, "Kiểm tra dung lượng ổ đĩa & tệp rác hệ thống");
    check_and_repair_disk(ctx);

    ctx.section(2, 6, "Kiểm tra gói phần mềm & khóa cài đặt (APT / DPKG)");
    check_and_repair_packages(ctx);

    ctx.section(
        3,
        6,
        "Kiểm tra quyền hệ thống, sudoers, D-Bus, Polkit & dịch vụ nền",
    );
    check_and_repair_system(ctx);

    ctx.section(
        4,
        6,
        "Kiểm tra giao diện Desktop, GDM3, GNOME Shell & tiện ích Typhon",
    );
    check_and_repair_desktop(ctx);

    ctx.section(
        5,
        6,
        "Kiểm tra kết nối Mạng, Wi-Fi & phân giải tên miền DNS",
    );
    check_and_repair_network(ctx);

    ctx.section(
        6,
        6,
        "Kiểm tra cấu hình Khởi động (/etc/fstab, initramfs & menu GRUB)",
    );
    check_and_repair_boot(ctx);

    ctx.save_state_and_summary();
    let root_p = ctx.path("/").to_string_lossy().into_owned();
    let _ = ctx.run_logged_cmd("df", &["-h", &root_p]);
    ctx.failed == 0
}

fn run_single_module<F>(ctx: &mut RepairContext, title: &str, func: F) -> bool
where
    F: FnOnce(&mut RepairContext),
{
    ctx.mode = RunMode::Fix;
    ctx.reset_counters();
    ctx.say(&format!("Bắt đầu sửa chuyên mục: {title}"));
    ctx.section(1, 1, title);
    func(ctx);
    ctx.save_state_and_summary();
    ctx.failed == 0
}

fn run_packages_pipeline(ctx: &mut RepairContext) -> bool {
    ctx.action = Action::Packages;
    ctx.force_cleanup = true;
    ctx.mode = RunMode::Fix;
    ctx.reset_counters();
    ctx.say("Bắt đầu sửa gói phần mềm & dọn dẹp ổ đĩa an toàn...");
    ctx.section(1, 2, "Kiểm tra & dọn dẹp dung lượng ổ đĩa");
    check_and_repair_disk(ctx);
    ctx.section(2, 2, "Gỡ khóa APT/DPKG bị kẹt & sửa gói phần mềm lỗi");
    check_and_repair_packages(ctx);
    ctx.save_state_and_summary();
    ctx.failed == 0
}

fn show_last_report(ctx: &RepairContext) {
    let p = &ctx.palette;
    println!(
        "\n{}╔══════════════════════════════════════════════════════════════════════╗{}",
        p.cyan, p.reset
    );
    println!(
        "{}║               BÁO CÁO LẦN KIỂM TRA / SỬA LỖI GẦN NHẤT                ║{}",
        p.cyan, p.reset
    );
    println!(
        "{}╚══════════════════════════════════════════════════════════════════════╝{}",
        p.cyan, p.reset
    );

    let st_file = ctx.path("/var/lib/typhon/last-repair");
    let lg_file = ctx.path("/var/log/typhon-repair.log");

    if let Ok(content) = fs::read_to_string(&st_file) {
        let mut t = "?";
        let mut m = "";
        let mut fnd = "0";
        let mut fxd = "0";
        let mut fld = "0";
        let mut bkp = "";
        for line in content.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k {
                    "time" => t = v,
                    "mode" => m = v,
                    "found" => fnd = v,
                    "fixed" => fxd = v,
                    "failed" => fld = v,
                    "backup" => bkp = v,
                    _ => {}
                }
            }
        }
        let m_vn = match m {
            "check" => "Chỉ quét kiểm tra",
            "undo" => "Hoàn tác thay đổi gần nhất",
            _ => "Tự động sửa lỗi",
        };
        println!("  • Thời gian   : {}", if t.is_empty() { "?" } else { t });
        println!("  • Chế độ chạy : {m_vn}");
        println!("  • Kết quả     : Phát hiện {fnd} lỗi | Đã sửa {fxd} | Chưa sửa được {fld}");
        if !bkp.is_empty() {
            println!("  • Bản sao lưu : {bkp}");
        }
    } else {
        println!("  (Chưa có bản tóm tắt nào tại {})", st_file.display());
    }

    println!(
        "\n{}── 40 dòng nhật ký gần nhất trong {} ──{}",
        p.blue,
        lg_file.display(),
        p.reset
    );

    let tmp_dir = env::var("TMPDIR").unwrap_or_else(|_| "/tmp".to_string());
    let fallback_lg = Path::new(&tmp_dir).join(format!("typhon-repair-check-{}.log", current_euid()));

    let log_text = fs::read_to_string(&lg_file)
        .or_else(|_| fs::read_to_string(&fallback_lg))
        .ok();

    if let Some(txt) = log_text {
        let lines: Vec<&str> = txt.lines().collect();
        let start = lines.len().saturating_sub(40);
        for l in &lines[start..] {
            println!("{l}");
        }
    } else {
        println!("  (Chưa có nhật ký nào được ghi)");
    }
    println!();
}

fn schedule_next_boot(ctx: &RepairContext) -> ExitCode {
    if !ctx.is_real_host() {
        eprintln!("Cần quyền quản trị trên hệ thống thật để đặt lịch khởi động.");
        return ExitCode::from(1);
    }
    if ctx.run_logged_cmd("grub-reboot", &["typhon-repair"]) {
        ctx.say(
            "Đã đặt lịch: lần khởi động máy tiếp theo sẽ tự động vào chế độ sửa lỗi 1 chạm từ GRUB.",
        );
        ExitCode::SUCCESS
    } else {
        eprintln!("Không đặt được grub-reboot typhon-repair.");
        ExitCode::from(1)
    }
}

fn run_undo_last(ctx: &mut RepairContext) -> bool {
    ctx.mode = RunMode::Undo;
    ctx.reset_counters();
    ctx.say("Đang tìm bản sao lưu hệ thống Typhon gần nhất để hoàn tác...");

    let mut undo_script = None;
    for d in list_backup_dirs_sorted_desc(&ctx.backups_dir) {
        let cand = d.join("UNDO.sh");
        if cand.is_file() {
            undo_script = Some(cand);
            break;
        }
    }

    let Some(script_path) = undo_script else {
        ctx.problem(format!(
            "Không tìm thấy bản sao lưu có kịch bản UNDO.sh nào trong {}",
            ctx.backups_dir.display()
        ));
        ctx.bad("chưa có bản sao lưu để hoàn tác");
        ctx.save_state_and_summary();
        return false;
    };

    let disp = script_path.display().to_string();
    ctx.problem(format!("Thực hiện hoàn tác từ {disp}"));

    if !ctx.root.is_empty() {
        ctx.info_note(&format!("Chế độ TYPHON_ROOT: chỉ ghi nhận {disp}"));
        ctx.save_state_and_summary();
        return true;
    }

    if ctx.run_logged_cmd("bash", &[&disp]) {
        ctx.ok(&format!("Đã hoàn tác thành công từ {disp}"));
        ctx.save_state_and_summary();
        true
    } else {
        ctx.bad(&disp);
        ctx.save_state_and_summary();
        false
    }
}

fn setup_grub_console() {
    let _ = Command::new("mount")
        .args(["-o", "remount,rw", "/"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    for d in ["/var/log", "/var/lib/typhon", "/var/backups", "/run"] {
        let _ = fs::create_dir_all(d);
    }

    if which("plymouth").is_some() {
        let _ = Command::new("plymouth")
            .arg("quit")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    // Enable UTF-8 mode on Linux VT
    print!("\x1b%G");
    let _ = io::stdout().flush();

    if which("setfont").is_some() {
        let fb_w: u32 = fs::read_to_string("/sys/class/graphics/fb0/virtual_size")
            .ok()
            .and_then(|s| s.trim().split(',').next()?.parse().ok())
            .unwrap_or(1920);

        let candidates: &[&str] = if fb_w >= 2500 {
            &[
                "/usr/share/consolefonts/Vietnamese-DejaVuBold43x24.psf.gz",
                "/usr/share/consolefonts/Vietnamese-DejaVuBold30x16.psf.gz",
                "/usr/share/consolefonts/Vietnamese-Fixed18.psf.gz",
                "/usr/share/consolefonts/Vietnamese-Fixed16.psf.gz",
            ]
        } else if fb_w >= 1360 {
            &[
                "/usr/share/consolefonts/Vietnamese-DejaVuBold30x16.psf.gz",
                "/usr/share/consolefonts/Vietnamese-Fixed18.psf.gz",
                "/usr/share/consolefonts/Vietnamese-Fixed16.psf.gz",
            ]
        } else {
            &[
                "/usr/share/consolefonts/Vietnamese-Fixed18.psf.gz",
                "/usr/share/consolefonts/Vietnamese-Fixed16.psf.gz",
            ]
        };

        if let Some(font) = candidates.iter().find(|f| Path::new(f).is_file()) {
            let _ = Command::new("setfont")
                .arg(font)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }

    let _ = fs::write("/proc/sys/kernel/printk", "1 4 1 7\n");
}

fn clear_screen() {
    print!("\x1b[2J\x1b[H");
    let _ = io::stdout().flush();
}

fn read_single_keypress_timeout(timeout_ms: i32) -> Option<u8> {
    unsafe {
        let mut orig: libc::termios = std::mem::zeroed();
        let has_termios = libc::tcgetattr(0, &mut orig) == 0;
        if has_termios {
            let mut raw = orig;
            raw.c_lflag &= !(libc::ICANON | libc::ECHO);
            raw.c_cc[libc::VMIN] = 0;
            raw.c_cc[libc::VTIME] = 0;
            let _ = libc::tcsetattr(0, libc::TCSANOW, &raw);
        }

        let mut pfd = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = libc::poll(&mut pfd, 1, timeout_ms);
        let mut key_out = None;
        if ready > 0 && (pfd.revents & libc::POLLIN) != 0 {
            let mut buf = [0u8; 1];
            if libc::read(0, buf.as_mut_ptr() as *mut libc::c_void, 1) == 1 {
                key_out = Some(buf[0]);
            }
        }

        if has_termios {
            let _ = libc::tcsetattr(0, libc::TCSANOW, &orig);
        }
        key_out
    }
}

fn run_grub_boot_mode(ctx: &mut RepairContext) -> ExitCode {
    setup_grub_console();
    clear_screen();

    let p_cyan = ctx.palette.cyan;
    let p_white = ctx.palette.white;
    let p_dim = ctx.palette.dim;
    let p_reset = ctx.palette.reset;

    println!("{p_cyan}╔══════════════════════════════════════════════════════════════════════╗{p_reset}");
    println!("{p_cyan}║     TYPHON HELP — TỰ CHẨN ĐOÁN & SỬA LỖI TOÀN MÁY TỪ MENU GRUB       ║{p_reset}");
    println!("{p_cyan}╚══════════════════════════════════════════════════════════════════════╝{p_reset}");
    println!("  {p_white}Bạn không cần biết lệnh Linux. Máy đang tự động tìm lỗi và sửa chữa...{p_reset}");
    println!("  {p_dim}An toàn tuyệt đối: Không bao giờ xóa dữ liệu cá nhân trong /home.{p_reset}");

    let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
    if cmdline_has_typhon_flag(&cmdline, "typhon.undo") {
        let _ = run_undo_last(ctx);
    } else {
        let _ = run_full_pipeline(ctx, RunMode::Fix);
    }

    unsafe {
        libc::sync();
    }

    let want_reboot = cmdline.contains("typhon-boot-repair.target");

    if is_tty_fd(0) {
        let p = &ctx.palette;
        println!(
            "{}────────────────────────────────────────────────────────────────────────{}",
            p.blue, p.reset
        );
        println!(
            "  Tùy chọn nhanh: {}[Enter]{} Khởi động vào máy ngay | {}[L]{} Xem log | {}[M]{} Mở menu Help | {}[S]{} Mở Shell cứu hộ",
            p.green, p.reset, p.yellow, p.reset, p.cyan, p.reset, p.white, p.reset
        );

        let mut sec = 10;
        while sec > 0 {
            if want_reboot {
                print!(
                    "\r  {}Máy sẽ tự động khởi động lại gọn gàng sau {:2} giây...{} ",
                    ctx.palette.green, sec, ctx.palette.reset
                );
            } else {
                print!(
                    "\r  {}Máy sẽ tiếp tục vào màn hình đăng nhập sau {:2} giây...{} ",
                    ctx.palette.green, sec, ctx.palette.reset
                );
            }
            let _ = io::stdout().flush();

            if let Some(ch) = read_single_keypress_timeout(1000) {
                println!();
                match ch {
                    b'l' | b'L' => {
                        if let Some(ref lp) = ctx.log_path {
                            if which("less").is_some() {
                                let _ = Command::new("less").env("LESSSECURE", "1").arg(lp).status();
                            } else if let Ok(txt) = fs::read_to_string(lp) {
                                println!("{txt}");
                                print!("Nhấn Enter để tiếp tục...");
                                let _ = io::stdout().flush();
                                let mut dummy = String::new();
                                let _ = io::stdin().read_line(&mut dummy);
                            }
                        }
                        run_interactive_menu(ctx, true);
                        break;
                    }
                    b'm' | b'M' => {
                        run_interactive_menu(ctx, true);
                        break;
                    }
                    // Whoever allowed "diagnose and repair" through pkexec did not allow a root shell.
                    b's' | b'S' if env::var_os("PKEXEC_UID").is_some() => {
                        println!("\nCửa sổ dòng lệnh cứu hộ chỉ mở khi khởi động từ menu GRUB.");
                    }
                    b's' | b'S' => {
                        println!(
                            "\n{}Đang mở cửa sổ dòng lệnh cứu hộ (gõ \"exit\" khi xong để khởi động lại máy)...{}",
                            ctx.palette.yellow, ctx.palette.reset
                        );
                        if Command::new("/bin/bash").arg("--login").status().is_err() {
                            let _ = Command::new("/bin/sh").status();
                        }
                        break;
                    }
                    _ => break,
                }
            }
            sec -= 1;
        }
        println!();
    } else {
        thread::sleep(Duration::from_secs(5));
    }

    unsafe {
        libc::sync();
    }

    if want_reboot {
        println!(
            "{}[Typhon Help]{} Đang khởi động lại vào hệ thống bình thường...",
            ctx.palette.green, ctx.palette.reset
        );
        if Command::new("systemctl")
            .args(["reboot", "--force", "--force"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return ExitCode::SUCCESS;
        }
        if Command::new("systemctl")
            .arg("reboot")
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return ExitCode::SUCCESS;
        }
        let _ = Command::new("reboot").status();
    }

    ExitCode::SUCCESS
}

fn quick_health_bar(ctx: &RepairContext) {
    let used = stat_fs_usage(&ctx.path("/"))
        .used_pct
        .map(|u| format!("{u}%"))
        .unwrap_or_else(|| "?".to_string());
    let failed_cnt = if which("systemctl").is_some() {
        list_systemd_failed_units().len()
    } else {
        0
    };
    let net_txt = if has_default_route() {
        "Đã kết nối"
    } else {
        "Chưa kết nối"
    };
    println!(
        "  {}Tình trạng nhanh:{} Ổ đĩa {} | Dịch vụ lỗi: {} | Mạng: {}",
        ctx.palette.bold, ctx.palette.reset, used, failed_cnt, net_txt
    );
}

fn pause_return(ctx: &RepairContext) {
    if !is_tty_fd(0) {
        return;
    }
    print!(
        "{}Nhấn phím Enter để quay lại bảng điều khiển Typhon Help...{}",
        ctx.palette.cyan, ctx.palette.reset
    );
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
}

fn run_interactive_menu(ctx: &mut RepairContext, from_grub: bool) {
    let stdin = io::stdin();
    loop {
        if is_tty_fd(1) {
            clear_screen();
        }
        let p = &ctx.palette;
        println!(
            "{}╔══════════════════════════════════════════════════════════════════════╗{}",
            p.cyan, p.reset
        );
        println!(
            "{}║       TYPHON HELP — TRUNG TÂM TỰ CHẨN ĐOÁN & SỬA LỖI TOÀN MÁY        ║{}",
            p.cyan, p.reset
        );
        println!(
            "{}╚══════════════════════════════════════════════════════════════════════╝{}",
            p.cyan, p.reset
        );
        quick_health_bar(ctx);
        println!(
            "  {}An toàn: Có sao lưu tự động • Không bao giờ xóa dữ liệu /home cá nhân{}\n",
            p.dim, p.reset
        );

        println!(
            "  {}[1]{} Tự động quét & sửa toàn bộ lỗi {}(Khuyên dùng){}",
            p.green, p.reset, p.green, p.reset
        );
        println!(
            "  {}[2]{} Quét chẩn đoán nhanh (Chỉ kiểm tra, không thay đổi máy)",
            p.cyan, p.reset
        );
        println!(
            "  {}[3]{} Sửa giao diện & màn hình đen (GDM3, GNOME Shell, tiện ích, Island)",
            p.cyan, p.reset
        );
        println!(
            "  {}[4]{} Sửa mạng & DNS (Wi-Fi, NetworkManager, phân giải tên miền)",
            p.cyan, p.reset
        );
        println!(
            "  {}[5]{} Sửa gói phần mềm & ổ đĩa (Gỡ khóa apt/dpkg, sửa gói hỏng, dọn rác)",
            p.cyan, p.reset
        );
        println!(
            "  {}[6]{} Khôi phục GRUB & khởi động (Kiểm tra fstab, initramfs, menu GRUB)",
            p.cyan, p.reset
        );
        println!(
            "  {}[7]{} Xem báo cáo lần sửa gần nhất (/var/log/typhon-repair.log)",
            p.cyan, p.reset
        );
        println!(
            "  {}[8]{} Đặt lịch tự sửa lỗi ở lần khởi động máy tiếp theo",
            p.blue, p.reset
        );
        println!(
            "  {}[9]{} Hoàn tác thay đổi hệ thống gần nhất (/var/backups)",
            p.blue, p.reset
        );
        if from_grub {
            println!(
                "  {}[0]{} Hoàn tất & Khởi động lại vào máy bình thường\n",
                p.yellow, p.reset
            );
        } else {
            println!("  {}[0]{} Thoát\n", p.yellow, p.reset);
        }

        print!(
            "{}Nhập số lựa chọn của bạn [1-9, 0 để thoát] (mặc định = 1): {}",
            p.bold, p.reset
        );
        let _ = io::stdout().flush();

        let mut buf = String::new();
        match stdin.lock().read_line(&mut buf) {
            Ok(0) | Err(_) => {
                println!();
                break;
            }
            Ok(_) => {}
        }
        let choice = buf.trim();
        let effective = if choice.is_empty() { "1" } else { choice };

        match effective {
            "1" => {
                ctx.action = Action::Auto;
                ctx.force_cleanup = false;
                let _ = run_full_pipeline(ctx, RunMode::Fix);
                pause_return(ctx);
            }
            "2" => {
                ctx.action = Action::Check;
                ctx.force_cleanup = false;
                let _ = run_full_pipeline(ctx, RunMode::Check);
                pause_return(ctx);
            }
            "3" => {
                ctx.action = Action::Desktop;
                let _ = run_single_module(
                    ctx,
                    "Sửa giao diện Desktop, màn hình đen & tiện ích Typhon",
                    check_and_repair_desktop,
                );
                pause_return(ctx);
            }
            "4" => {
                ctx.action = Action::Network;
                let _ = run_single_module(
                    ctx,
                    "Sửa kết nối Mạng, Wi-Fi & phân giải tên miền DNS",
                    check_and_repair_network,
                );
                pause_return(ctx);
            }
            "5" => {
                let _ = run_packages_pipeline(ctx);
                pause_return(ctx);
            }
            "6" => {
                ctx.action = Action::Boot;
                let _ = run_single_module(
                    ctx,
                    "Khôi phục menu GRUB, initramfs & cấu hình khởi động /etc/fstab",
                    check_and_repair_boot,
                );
                pause_return(ctx);
            }
            "7" => {
                show_last_report(ctx);
                pause_return(ctx);
            }
            "8" => {
                if ctx.is_real_host() && ctx.run_logged_cmd("grub-reboot", &["typhon-repair"]) {
                    ctx.say(
                        "Đã đặt thành công! Lần khởi động tới máy sẽ tự chạy chế độ sửa lỗi 1 chạm từ GRUB.",
                    );
                } else {
                    println!(
                        "  {}Không đặt được lịch khởi động GRUB.{}",
                        ctx.palette.red, ctx.palette.reset
                    );
                }
                pause_return(ctx);
            }
            "9" => {
                let _ = run_undo_last(ctx);
                pause_return(ctx);
            }
            "0" | "q" | "Q" | "exit" => {
                println!("Tạm biệt!");
                break;
            }
            other => {
                println!(
                    "  {}Lựa chọn \"{other}\" không hợp lệ, vui lòng nhập số từ 0 đến 9.{}",
                    ctx.palette.yellow, ctx.palette.reset
                );
                thread::sleep(Duration::from_secs(1));
            }
        }
    }
}

fn main() -> ExitCode {
    let parsed = match parse_cli_args(env::args().skip(1)) {
        Ok(p) => p,
        Err(bad_arg) => {
            eprintln!("Typhon Help: tham số không hợp lệ: {bad_arg}");
            eprintln!("Chạy \"typhon-help --help\" để xem hướng dẫn.");
            return ExitCode::from(2);
        }
    };

    match parsed.action {
        Action::Help => {
            show_help();
            return ExitCode::SUCCESS;
        }
        Action::Version => {
            println!("typhon-help {VERSION}");
            return ExitCode::SUCCESS;
        }
        _ => {}
    }

    if let Err(code) = escalate_if_needed(parsed.action) {
        return code;
    }

    let mut ctx = RepairContext::new(parsed.action, parsed.force_cleanup);

    let ok = match parsed.action {
        Action::Menu => {
            run_interactive_menu(&mut ctx, false);
            true
        }
        Action::Auto => run_full_pipeline(&mut ctx, RunMode::Fix),
        Action::Check => run_full_pipeline(&mut ctx, RunMode::Check),
        Action::Desktop => run_single_module(
            &mut ctx,
            "Sửa giao diện Desktop, màn hình đen & tiện ích Typhon",
            check_and_repair_desktop,
        ),
        Action::Network => run_single_module(
            &mut ctx,
            "Sửa kết nối Mạng, Wi-Fi & phân giải tên miền DNS",
            check_and_repair_network,
        ),
        Action::Packages => run_packages_pipeline(&mut ctx),
        Action::Boot => run_single_module(
            &mut ctx,
            "Khôi phục menu GRUB, initramfs & cấu hình khởi động /etc/fstab",
            check_and_repair_boot,
        ),
        Action::System => run_single_module(
            &mut ctx,
            "Sửa quyền hệ thống, sudoers, D-Bus, Polkit & systemd",
            check_and_repair_system,
        ),
        Action::Report => {
            show_last_report(&ctx);
            true
        }
        Action::Schedule => return schedule_next_boot(&ctx),
        Action::Undo => run_undo_last(&mut ctx),
        Action::GrubBoot => return run_grub_boot_mode(&mut ctx),
        Action::Help | Action::Version => true,
    };

    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{is_valid_json, prefixed_path, version_cmp};
    use crate::modules::{
        add_nofail_to_fstab_spec, comment_out_bad_fstab_lines, find_fstab_syntax_errors,
        has_valid_nameserver, parse_journal_disk_usage_mb,
    };
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn cli_flags_match_bash_behavior() {
        assert_eq!(
            parse_cli_args::<[&str; 0], &str>([]).unwrap(),
            ParsedCli {
                action: Action::Menu,
                force_cleanup: false
            }
        );
        for (flag, expected) in [
            ("--auto", Action::Auto),
            ("--fix", Action::Auto),
            ("--fix-all", Action::Auto),
            ("--check", Action::Check),
            ("-c", Action::Check),
            ("--desktop", Action::Desktop),
            ("--network", Action::Network),
            ("--boot", Action::Boot),
            ("--system", Action::System),
            ("--report", Action::Report),
            ("--log", Action::Report),
            ("--status", Action::Report),
            ("--schedule", Action::Schedule),
            ("--undo-last", Action::Undo),
            ("--undo", Action::Undo),
            ("--grub-boot", Action::GrubBoot),
            ("--help", Action::Help),
            ("-h", Action::Help),
            ("--version", Action::Version),
            ("-V", Action::Version),
        ] {
            let res = parse_cli_args([flag]).unwrap();
            assert_eq!(res.action, expected, "flag {flag}");
        }

        let pkg = parse_cli_args(["--packages"]).unwrap();
        assert_eq!(pkg.action, Action::Packages);
        assert!(pkg.force_cleanup);

        assert!(parse_cli_args(["--unknown-flag"]).is_err());
    }

    #[test]
    fn json_validator_handles_valid_and_corrupt_metadata() {
        assert!(is_valid_json(
            r#"{"uuid": "island@typhon", "name": "Dynamic Island", "shell-version": ["46", "47"], "version": 2}"#
        ));
        assert!(is_valid_json(r#"{"escaped": "line\n\u00e9", "ok": true, "n": null}"#));
        assert!(!is_valid_json(""));
        assert!(!is_valid_json("{broken json"));
        assert!(!is_valid_json(r#"{"trailing": 1,}"#));
    }

    #[test]
    fn fstab_parser_and_fixer_preserve_valid_lines() {
        let fstab = "\
# /etc/fstab
UUID=1111-2222 / ext4 errors=remount-ro 0 1
/dev/sdb1 /mnt/broken
UUID=3333-4444 /mnt/usb ext4 defaults 0 2
";
        let errs = find_fstab_syntax_errors(fstab);
        assert_eq!(errs, vec!["3:/dev/sdb1 /mnt/broken"]);

        let fixed = comment_out_bad_fstab_lines(fstab);
        assert!(fixed.contains("# [Typhon Help vô hiệu hóa dòng lỗi] /dev/sdb1 /mnt/broken"));
        assert!(fixed.contains("UUID=1111-2222 / ext4 errors=remount-ro 0 1"));

        let with_nofail = add_nofail_to_fstab_spec(&fixed, "UUID=3333-4444");
        assert!(with_nofail.contains("UUID=3333-4444 /mnt/usb ext4 defaults,nofail 0 2"));
    }

    #[test]
    fn helpers_parse_journal_dns_versions_and_cmdline() {
        assert_eq!(
            parse_journal_disk_usage_mb(
                "Archived and active journals take up 256.4M in the file system."
            ),
            256
        );
        assert_eq!(
            parse_journal_disk_usage_mb("Archived and active journals take up 1.5G in the file system."),
            1536
        );
        assert!(has_valid_nameserver("# comment\n  nameserver 1.1.1.1\n"));
        assert!(!has_valid_nameserver("# nameserver 1.1.1.1\nsearch local\n"));

        assert_eq!(
            version_cmp("6.8.0-45-generic", "6.11.0-9-generic"),
            std::cmp::Ordering::Less
        );
        assert!(cmdline_has_typhon_flag(
            "BOOT_IMAGE=/vmlinuz typhon.repair=1 quiet",
            "typhon.repair"
        ));
        assert!(!cmdline_has_typhon_flag(
            "BOOT_IMAGE=/vmlinuz quiet",
            "typhon.repair"
        ));
        assert_eq!(
            prefixed_path("/tmp/sandbox", "/etc/fstab"),
            std::path::PathBuf::from("/tmp/sandbox/etc/fstab")
        );
    }

    #[test]
    fn typhon_root_sandbox_repairs_all_modules_and_preserves_home() {
        let base = env::temp_dir().join(format!(
            "typhon-help-sandbox-test-{}-{}",
            std::process::id(),
            current_euid()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        // 1. User data in /home MUST NEVER BE DELETED OR ALTERED
        let user_doc = base.join("home/phuc/tai-lieu-quan-trong.txt");
        fs::create_dir_all(user_doc.parent().unwrap()).unwrap();
        fs::write(&user_doc, "Dữ liệu cá nhân tuyệt đối an toàn").unwrap();

        // 2. Module 1: stale crash dump in /var/crash
        let crash_file = base.join("var/crash/_usr_bin_gnome-shell.1000.crash");
        fs::create_dir_all(crash_file.parent().unwrap()).unwrap();
        fs::write(&crash_file, "crash report").unwrap();

        // 3. Module 3: wrong permissions on /tmp (0755 instead of 1777) & /etc/sudoers.d/custom (0666)
        let tmp_dir = base.join("tmp");
        fs::create_dir_all(&tmp_dir).unwrap();
        fs::set_permissions(&tmp_dir, fs::Permissions::from_mode(0o755)).unwrap();

        let sudoers_custom = base.join("etc/sudoers.d/99-typhon-test");
        fs::create_dir_all(sudoers_custom.parent().unwrap()).unwrap();
        fs::write(&sudoers_custom, "phuc ALL=(ALL) NOPASSWD: ALL\n").unwrap();
        fs::set_permissions(&sudoers_custom, fs::Permissions::from_mode(0o666)).unwrap();

        // 4. Module 4: broken /etc/gdm3/custom.conf, missing /etc/dconf/profile/user, corrupt extension
        let gdm_conf = base.join("etc/gdm3/custom.conf");
        fs::create_dir_all(gdm_conf.parent().unwrap()).unwrap();
        fs::write(&gdm_conf, "corrupted_gdm_config_without_daemon_header\n").unwrap();

        fs::create_dir_all(base.join("etc/dconf/db/local.d")).unwrap();

        let bad_ext = base.join("usr/share/gnome-shell/extensions/bad@example.com");
        fs::create_dir_all(&bad_ext).unwrap();
        fs::write(bad_ext.join("metadata.json"), "{invalid json").unwrap();
        fs::write(bad_ext.join("extension.js"), "// broken").unwrap();

        // 5. Module 5: broken /etc/resolv.conf without nameserver
        let resolv = base.join("etc/resolv.conf");
        fs::write(&resolv, "# empty broken resolv.conf\n").unwrap();

        // 6. Module 6: malformed /etc/fstab + non-executable /etc/grub.d/42_typhon
        let fstab = base.join("etc/fstab");
        fs::write(
            &fstab,
            "UUID=abcd-1234 / ext4 defaults 0 1\n/dev/sdc1 /mnt/bad_entry_only_two_cols\n",
        )
        .unwrap();

        let grub_42 = base.join("etc/grub.d/42_typhon");
        fs::create_dir_all(grub_42.parent().unwrap()).unwrap();
        fs::write(&grub_42, "#!/bin/sh\necho menuentry\n").unwrap();
        fs::set_permissions(&grub_42, fs::Permissions::from_mode(0o644)).unwrap();

        // Run full repair inside TYPHON_ROOT sandbox!
        env::set_var("TYPHON_ROOT", &base);
        let mut ctx = RepairContext::new(Action::Auto, false);
        let ok = run_full_pipeline(&mut ctx, RunMode::Fix);
        env::remove_var("TYPHON_ROOT");

        assert!(ok, "sandbox repair should finish with 0 failures");
        assert!(ctx.found >= 7, "expected >=7 detected issues, got {}", ctx.found);
        assert_eq!(ctx.failed, 0);

        // Verify all sandbox fixes:
        // (a) /home untouched!
        assert_eq!(
            fs::read_to_string(&user_doc).unwrap(),
            "Dữ liệu cá nhân tuyệt đối an toàn"
        );
        // (b) Crash file cleaned
        assert!(!crash_file.exists());
        // (c) /tmp restored to 1777 & sudoers.d restored to 0440
        assert_eq!(
            fs::metadata(&tmp_dir).unwrap().permissions().mode() & 0o7777,
            0o1777
        );
        assert_eq!(
            fs::metadata(&sudoers_custom).unwrap().permissions().mode() & 0o7777,
            0o440
        );
        // (d) GDM3 config, dconf profile, and broken extension isolated
        assert!(fs::read_to_string(&gdm_conf).unwrap().contains("[daemon]"));
        assert!(fs::read_to_string(base.join("etc/dconf/profile/user"))
            .unwrap()
            .contains("system-db:local"));
        assert!(!bad_ext.exists());
        assert!(ctx
            .bk_dir
            .join("disabled-extensions/bad@example.com")
            .is_dir());
        // (e) /etc/resolv.conf restored with fallback DNS
        let resolv_after = fs::read_to_string(&resolv).unwrap();
        assert!(has_valid_nameserver(&resolv_after));
        assert!(resolv_after.contains("1.1.1.1"));
        // (f) /etc/fstab malformed line commented out & 42_typhon chmod 0755
        let fstab_after = fs::read_to_string(&fstab).unwrap();
        assert!(fstab_after.contains("# [Typhon Help vô hiệu hóa dòng lỗi]"));
        assert_eq!(
            fs::metadata(&grub_42).unwrap().permissions().mode() & 0o777,
            0o755
        );
        // (g) Backups, UNDO.sh, log & state summary written cleanly
        assert!(ctx.bk_dir.is_dir());
        assert!(ctx.bk_dir.join("UNDO.sh").is_file());
        assert!(base.join("var/log/typhon-repair.log").is_file());
        let state = fs::read_to_string(base.join("var/lib/typhon/last-repair")).unwrap();
        assert!(state.contains("mode=fix"));
        assert!(state.contains("failed=0"));

        let _ = fs::remove_dir_all(&base);
    }
}
