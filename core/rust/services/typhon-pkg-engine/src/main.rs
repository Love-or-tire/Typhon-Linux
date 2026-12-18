use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;

#[derive(Clone)]
struct AppItem {
    id: String,
    name: String,
    summary: String,
    category: String,
    source: String, // "webapp" | "apt" | "flatpak"
    package: String,
    icon: String,
    keywords: Vec<String>,
    webapp_class: String,
    installed: bool,
}

fn curated_apps() -> Vec<AppItem> {
    vec![
        AppItem {
            id: "zalo".into(),
            name: "Zalo".into(),
            summary: "Nhắn tin, gọi video và làm việc nhóm phổ biến tại Việt Nam (cửa sổ riêng siêu nhẹ)".into(),
            category: "Liên lạc".into(),
            source: "webapp".into(),
            package: "https://chat.zalo.me".into(),
            icon: "mail-send".into(),
            keywords: vec!["zalo".into(), "chat".into(), "nhắn tin".into(), "việt nam".into()],
            webapp_class: "TyphonZalo".into(),
            installed: false,
        },
        AppItem {
            id: "facebook".into(),
            name: "Facebook".into(),
            summary: "Mạng xã hội Facebook chạy dạng ứng dụng độc lập, tích hợp chặn quảng cáo".into(),
            category: "Mạng xã hội".into(),
            source: "webapp".into(),
            package: "https://www.facebook.com".into(),
            icon: "web-browser".into(),
            keywords: vec!["facebook".into(), "fb".into(), "mạng xã hội".into(), "social".into()],
            webapp_class: "TyphonFacebook".into(),
            installed: false,
        },
        AppItem {
            id: "messenger".into(),
            name: "Messenger".into(),
            summary: "Trò chuyện Facebook Messenger cửa sổ riêng biệt, nhận thông báo tức thì".into(),
            category: "Liên lạc".into(),
            source: "webapp".into(),
            package: "https://www.messenger.com".into(),
            icon: "user-available".into(),
            keywords: vec!["messenger".into(), "chat".into(), "facebook".into(), "nhắn tin".into()],
            webapp_class: "TyphonMessenger".into(),
            installed: false,
        },
        AppItem {
            id: "google-chrome".into(),
            name: "Google Chrome".into(),
            summary: "Trình duyệt web nhanh, ổn định, tích hợp sẵn chặn quảng cáo Typhon Shield".into(),
            category: "Internet".into(),
            source: "apt".into(),
            package: "google-chrome-stable".into(),
            icon: "google-chrome".into(),
            keywords: vec!["chrome".into(), "trình duyệt".into(), "browser".into(), "google".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "telegram".into(),
            name: "Telegram".into(),
            summary: "Ứng dụng nhắn tin siêu nhanh, bảo mật và đồng bộ đa thiết bị".into(),
            category: "Liên lạc".into(),
            source: "apt".into(),
            package: "telegram-desktop".into(),
            icon: "telegram".into(),
            keywords: vec!["telegram".into(), "chat".into(), "nhắn tin".into(), "tele".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "vlc".into(),
            name: "VLC Media Player".into(),
            summary: "Trình phát video và nhạc đa định dạng, nhẹ và mượt".into(),
            category: "Giải trí".into(),
            source: "apt".into(),
            package: "vlc".into(),
            icon: "vlc".into(),
            keywords: vec!["vlc".into(), "video".into(), "phim".into(), "nhạc".into(), "media".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "spotify".into(),
            name: "Spotify".into(),
            summary: "Nghe nhạc trực tuyến và podcast chất lượng cao".into(),
            category: "Giải trí".into(),
            source: "flatpak".into(),
            package: "com.spotify.Client".into(),
            icon: "audio-x-generic".into(),
            keywords: vec!["spotify".into(), "nhạc".into(), "music".into(), "podcast".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "discord".into(),
            name: "Discord".into(),
            summary: "Trò chuyện giọng nói, video và cộng đồng game/làm việc".into(),
            category: "Liên lạc".into(),
            source: "flatpak".into(),
            package: "com.discordapp.Discord".into(),
            icon: "call-start".into(),
            keywords: vec!["discord".into(), "voice".into(), "chat".into(), "game".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "libreoffice".into(),
            name: "LibreOffice".into(),
            summary: "Bộ ứng dụng văn phòng Word, Excel, PowerPoint miễn phí tương thích cao".into(),
            category: "Văn phòng".into(),
            source: "apt".into(),
            package: "libreoffice".into(),
            icon: "x-office-document".into(),
            keywords: vec!["office".into(), "word".into(), "excel".into(), "văn phòng".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "onlyoffice".into(),
            name: "ONLYOFFICE Desktop".into(),
            summary: "Bộ văn phòng giao diện giống Microsoft Office, mở file .docx/.xlsx chuẩn xác".into(),
            category: "Văn phòng".into(),
            source: "flatpak".into(),
            package: "org.onlyoffice.desktopeditors".into(),
            icon: "x-office-spreadsheet".into(),
            keywords: vec!["onlyoffice".into(), "word".into(), "excel".into(), "office".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "vscode".into(),
            name: "Visual Studio Code".into(),
            summary: "Trình soạn thảo mã nguồn phổ biến nhất cho lập trình viên".into(),
            category: "Công cụ".into(),
            source: "flatpak".into(),
            package: "com.visualstudio.code".into(),
            icon: "accessories-text-editor".into(),
            keywords: vec!["vscode".into(), "code".into(), "lập trình".into(), "dev".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "steam".into(),
            name: "Steam (Chơi Game PC / Proton)".into(),
            summary: "Chơi game Windows/PC trực tiếp qua Proton, tự cô lập từng game không xung đột".into(),
            category: "Game & Windows".into(),
            source: "apt".into(),
            package: "steam-installer".into(),
            icon: "applications-games".into(),
            keywords: vec!["steam".into(), "game".into(), "chơi game".into(), "proton".into(), "windows".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "bottles".into(),
            name: "Bottles (Chạy .exe không xung đột)".into(),
            summary: "Mỗi phần mềm/game .exe Windows chạy trong 1 hộp cát riêng biệt, kèm DXVK & cài đặt 1-chạm".into(),
            category: "Game & Windows".into(),
            source: "flatpak".into(),
            package: "com.usebottles.bottles".into(),
            icon: "application-x-ms-dos-executable".into(),
            keywords: vec!["exe".into(), "windows".into(), "win".into(), "bottles".into(), "wine".into(), "game".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "heroic".into(),
            name: "Heroic Games Launcher".into(),
            summary: "Tải và chơi game từ Epic Games, GOG và Amazon Games trên Typhon".into(),
            category: "Game & Windows".into(),
            source: "flatpak".into(),
            package: "com.heroicgameslauncher.hgl".into(),
            icon: "applications-games".into(),
            keywords: vec!["heroic".into(), "epic".into(), "gog".into(), "game".into(), "windows".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "lutris".into(),
            name: "Lutris (Quản lý Game Windows)".into(),
            summary: "Cài đặt game Windows/Battle.net/EA/Ubisoft tự động cấu hình sẵn driver tối ưu".into(),
            category: "Game & Windows".into(),
            source: "apt".into(),
            package: "lutris".into(),
            icon: "applications-games".into(),
            keywords: vec!["lutris".into(), "game".into(), "windows".into(), "exe".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "typhon-win-runtime".into(),
            name: "Nhân chạy .exe Typhon (Wine + DXVK)".into(),
            summary: "Cài nền Wine + DXVK để nhấp đúp file .exe chạy trong hộp cát riêng như Windows".into(),
            category: "Game & Windows".into(),
            source: "apt".into(),
            package: "wine".into(),
            icon: "system-run".into(),
            keywords: vec!["wine".into(), "exe".into(), "windows".into(), "dxvk".into(), "chạy exe".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "youtube".into(),
            name: "YouTube".into(),
            summary: "Xem video YouTube cửa sổ riêng, tự động chặn quảng cáo qua Chrome Typhon".into(),
            category: "Giải trí".into(),
            source: "webapp".into(),
            package: "https://www.youtube.com".into(),
            icon: "video-x-generic".into(),
            keywords: vec!["youtube".into(), "yt".into(), "video".into(), "xem phim".into()],
            webapp_class: "TyphonYouTube".into(),
            installed: false,
        },
        AppItem {
            id: "qbittorrent".into(),
            name: "qBittorrent".into(),
            summary: "Trình tải file Torrent nhẹ, mã nguồn mở, không quảng cáo".into(),
            category: "Internet".into(),
            source: "apt".into(),
            package: "qbittorrent".into(),
            icon: "folder-download".into(),
            keywords: vec!["torrent".into(), "qbittorrent".into(), "tải".into(), "download".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "obsidian".into(),
            name: "Obsidian".into(),
            summary: "Ghi chú thông minh dạng Markdown và liên kết tri thức".into(),
            category: "Văn phòng".into(),
            source: "flatpak".into(),
            package: "md.obsidian.Obsidian".into(),
            icon: "accessories-dictionary".into(),
            keywords: vec!["obsidian".into(), "note".into(), "ghi chú".into(), "markdown".into()],
            webapp_class: String::new(),
            installed: false,
        },
        AppItem {
            id: "thunderbird".into(),
            name: "Thunderbird Mail".into(),
            summary: "Quản lý nhiều tài khoản email, lịch làm việc và danh bạ".into(),
            category: "Văn phòng".into(),
            source: "apt".into(),
            package: "thunderbird".into(),
            icon: "mail-unread".into(),
            keywords: vec!["mail".into(), "email".into(), "thunderbird".into(), "thư".into()],
            webapp_class: String::new(),
            installed: false,
        },
    ]
}

fn home_dir() -> PathBuf {
    env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

fn webapp_desktop_path(app_id: &str) -> PathBuf {
    home_dir()
        .join(".local/share/applications")
        .join(format!("typhon-webapp-{app_id}.desktop"))
}

fn installed_apt_set() -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(out) = Command::new("dpkg-query")
        .args(["-W", "-f=${Package}\t${Status}\n"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some((pkg, status)) = line.split_once('\t') {
                    if status.contains("install ok installed") {
                        set.insert(pkg.to_string());
                    }
                }
            }
        }
    }
    set
}

fn installed_flatpak_set() -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(out) = Command::new("flatpak")
        .args(["list", "--app", "--columns=application"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let id = line.trim();
                if !id.is_empty() {
                    set.insert(id.to_string());
                }
            }
        }
    }
    set
}

fn search_apt_live(query: &str, exclude: &HashSet<String>) -> Vec<AppItem> {
    if query.len() < 2 {
        return Vec::new();
    }
    let out = match Command::new("apt-cache")
        .args(["search", "--names-only", query])
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut items = Vec::new();
    for line in text.lines() {
        let Some((pkg, desc)) = line.split_once(" - ") else {
            continue;
        };
        let pkg = pkg.trim();
        if exclude.contains(pkg)
            || pkg.starts_with("lib")
            || pkg.starts_with("python3-")
            || pkg.starts_with("gir1.2-")
            || pkg.starts_with("fonts-")
            || pkg.starts_with("node-")
            || pkg.starts_with("golang-")
            || pkg.ends_with("-dev")
            || pkg.ends_with("-doc")
            || pkg.ends_with("-dbg")
            || pkg.ends_with("-dbgsym")
            || pkg.ends_with("-common")
            || pkg.ends_with("-data")
            || pkg.ends_with("-l10n")
        {
            continue;
        }
        items.push(AppItem {
            id: format!("apt-{pkg}"),
            name: pkg.to_string(),
            summary: desc.trim().to_string(),
            category: "Kho hệ thống".into(),
            source: "apt".into(),
            package: pkg.to_string(),
            icon: "package-x-generic".into(),
            keywords: Vec::new(),
            webapp_class: String::new(),
            installed: false,
        });
        if items.len() >= 18 {
            break;
        }
    }
    items
}

fn search_flatpak_live(query: &str, exclude: &HashSet<String>) -> Vec<AppItem> {
    if query.len() < 2 {
        return Vec::new();
    }
    let out = match Command::new("timeout")
        .args([
            "2",
            "flatpak",
            "search",
            "--columns=name,description,application",
            query,
        ])
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut items = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let name = parts[0].trim();
        let desc = parts[1].trim();
        let app_id = parts[2].trim();
        if app_id.is_empty() || exclude.contains(app_id) {
            continue;
        }
        items.push(AppItem {
            id: format!("fp-{app_id}"),
            name: if name.is_empty() { app_id } else { name }.to_string(),
            summary: if desc.is_empty() { app_id } else { desc }.to_string(),
            category: "Flatpak".into(),
            source: "flatpak".into(),
            package: app_id.to_string(),
            icon: "system-software-install".into(),
            keywords: Vec::new(),
            webapp_class: String::new(),
            installed: false,
        });
        if items.len() >= 10 {
            break;
        }
    }
    items
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn cmd_search(query: &str, category: &str) {
    let q_lower = query.trim().to_lowercase();
    let curated_all = curated_apps();

    let apt_exclude: HashSet<String> = curated_all
        .iter()
        .filter(|a| a.source == "apt")
        .map(|a| a.package.clone())
        .collect();
    let fp_exclude: HashSet<String> = curated_all
        .iter()
        .filter(|a| a.source == "flatpak")
        .map(|a| a.package.clone())
        .collect();

    let q_for_apt = query.trim().to_string();
    let q_for_fp = query.trim().to_string();

    let t_apt_inst = thread::spawn(installed_apt_set);
    let t_fp_inst = thread::spawn(installed_flatpak_set);
    let t_apt_search = thread::spawn(move || search_apt_live(&q_for_apt, &apt_exclude));
    let t_fp_search = thread::spawn(move || search_flatpak_live(&q_for_fp, &fp_exclude));

    let mut results: Vec<AppItem> = curated_all
        .into_iter()
        .filter(|item| {
            if category != "Tất cả" && item.category != category {
                return false;
            }
            if q_lower.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {} {}",
                item.name,
                item.summary,
                item.package,
                item.keywords.join(" ")
            )
            .to_lowercase();
            hay.contains(&q_lower)
        })
        .collect();

    if !q_lower.is_empty() {
        if let Ok(mut apt_res) = t_apt_search.join() {
            results.append(&mut apt_res);
        }
        if let Ok(mut fp_res) = t_fp_search.join() {
            results.append(&mut fp_res);
        }
    }

    let apt_installed = t_apt_inst.join().unwrap_or_default();
    let fp_installed = t_fp_inst.join().unwrap_or_default();

    for item in &mut results {
        item.installed = match item.source.as_str() {
            "webapp" => webapp_desktop_path(&item.id).exists(),
            "apt" => apt_installed.contains(&item.package),
            "flatpak" => fp_installed.contains(&item.package),
            _ => false,
        };
    }

    println!("[");
    for (i, item) in results.iter().enumerate() {
        let comma = if i + 1 < results.len() { "," } else { "" };
        println!(
            "  {{\"id\":\"{}\",\"name\":\"{}\",\"summary\":\"{}\",\"category\":\"{}\",\"source\":\"{}\",\"package\":\"{}\",\"icon\":\"{}\",\"webapp_class\":\"{}\",\"installed\":{}}}{}",
            json_escape(&item.id),
            json_escape(&item.name),
            json_escape(&item.summary),
            json_escape(&item.category),
            json_escape(&item.source),
            json_escape(&item.package),
            json_escape(&item.icon),
            json_escape(&item.webapp_class),
            item.installed,
            comma
        );
    }
    println!("]");
}

fn detect_chrome() -> String {
    for bin in [
        "google-chrome-stable",
        "google-chrome",
        "chromium",
        "chromium-browser",
    ] {
        if let Ok(out) = Command::new("which").arg(bin).output() {
            if out.status.success() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !p.is_empty() {
                    return p;
                }
            }
        }
    }
    "google-chrome-stable".to_string()
}

fn run_stream(program: &str, args: &[&str]) -> i32 {
    println!("$ {} {}", program, args.join(" "));
    let mut child = match Command::new(program)
        .args(args)
        .env("DEBIAN_FRONTEND", "noninteractive")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Lỗi khởi chạy lệnh: {e}");
            return 1;
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let t_err = thread::spawn(move || {
        if let Some(err) = stderr {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                println!("{line}");
            }
        }
    });

    if let Some(out) = stdout {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            println!("{line}");
        }
    }
    let _ = t_err.join();

    child.wait().ok().and_then(|s| s.code()).unwrap_or(1)
}

/// Debian names start with a lowercase letter or digit (Flatpak IDs do too in practice). A leading
/// '-' would be read as an option, and a trailing '-' makes `apt-get install` remove the package.
fn sanitize_pkg_name(pkg: &str) -> bool {
    pkg.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && !pkg.ends_with('-')
        && pkg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | ':'))
}

fn install_publisher_icon(app_id: &str) -> Option<String> {
    let exe_dir = env::current_exe().ok()?.parent()?.to_path_buf();
    let candidates = [
        exe_dir.join("icons").join(format!("{app_id}.png")),
        PathBuf::from("/usr/share/typhon/center/icons").join(format!("{app_id}.png")),
    ];
    let src = candidates.into_iter().find(|p| p.exists())?;
    let dest_dir = home_dir().join(".local/share/icons/typhon-apps");
    let _ = fs::create_dir_all(&dest_dir);
    let dest = dest_dir.join(format!("{app_id}.png"));
    fs::copy(&src, &dest).ok()?;
    Some(dest.to_string_lossy().to_string())
}

fn override_system_desktop_icon(pkg: &str, app_id: &str, icon_path: &str) {
    let candidates = [
        format!("/usr/share/applications/{pkg}.desktop"),
        format!("/usr/share/applications/{app_id}.desktop"),
        "/usr/share/applications/org.telegram.desktop.desktop".to_string(),
        "/usr/share/applications/steam.desktop".to_string(),
        "/usr/share/applications/vlc.desktop".to_string(),
        "/usr/share/applications/google-chrome.desktop".to_string(),
        "/usr/share/applications/net.lutris.Lutris.desktop".to_string(),
        "/usr/share/applications/org.qbittorrent.qBittorrent.desktop".to_string(),
        "/usr/share/applications/thunderbird.desktop".to_string(),
        format!(
            "{}/.local/share/flatpak/exports/share/applications/{pkg}.desktop",
            home_dir().display()
        ),
    ];
    for src in candidates {
        let p = PathBuf::from(&src);
        if !p.exists() {
            continue;
        }
        let stem_lower = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !stem_lower.contains(&app_id.replace("google-", ""))
            && !stem_lower.contains(&pkg.to_lowercase())
        {
            continue;
        }
        if let Ok(content) = fs::read_to_string(&p) {
            let mut out = String::new();
            let mut replaced = false;
            for line in content.lines() {
                if line.starts_with("Icon=") && !replaced {
                    out.push_str(&format!("Icon={icon_path}\n"));
                    replaced = true;
                } else {
                    out.push_str(line);
                    out.push('\n');
                }
            }
            let dest_dir = home_dir().join(".local/share/applications");
            let _ = fs::create_dir_all(&dest_dir);
            if let Some(fname) = p.file_name() {
                let _ = fs::write(dest_dir.join(fname), out);
            }
            break;
        }
    }
}

fn cmd_install(args: &[String]) -> i32 {
    if args.len() < 6 {
        eprintln!("Thiếu tham số install");
        return 2;
    }
    let source = &args[0];
    let id = &args[1];
    let name = &args[2];
    let package = &args[3];
    let icon = &args[4];
    let summary = &args[5];
    let wm_class = args.get(6).map(String::as_str).unwrap_or("");

    let squircle_icon = install_publisher_icon(id);
    let final_icon = squircle_icon.as_deref().unwrap_or(icon);

    match source.as_str() {
        "webapp" => {
            println!("PROGRESS:25");
            let path = webapp_desktop_path(id);
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let chrome = detect_chrome();
            let cls = if wm_class.is_empty() {
                format!("Typhon{id}")
            } else {
                wm_class.to_string()
            };
            println!("PROGRESS:65");
            let content = format!(
                "[Desktop Entry]\nVersion=1.0\nType=Application\nName={name}\nComment={summary}\nExec={chrome} --app={package} --class={cls}\nIcon={final_icon}\nTerminal=false\nCategories=Network;Chat;\nStartupWMClass={cls}\n"
            );
            if let Err(e) = fs::write(&path, content) {
                eprintln!("Không thể ghi file lối tắt: {e}");
                return 1;
            }
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
            println!("PROGRESS:100");
            0
        }
        "apt" => {
            if !sanitize_pkg_name(package) {
                eprintln!("Tên gói không hợp lệ: {package}");
                return 2;
            }
            println!("PROGRESS:10");
            let sh_cmd = format!(
                "echo PROGRESS:20; apt-get update -qq && echo PROGRESS:45 && apt-get install -y -- {package} && echo PROGRESS:95"
            );
            let code = run_stream("pkexec", &["bash", "-c", &sh_cmd]);
            if code == 0 {
                if let Some(ref ic) = squircle_icon {
                    override_system_desktop_icon(package, id, ic);
                }
                println!("PROGRESS:100");
            }
            code
        }
        "flatpak" => {
            if !sanitize_pkg_name(package) {
                eprintln!("Mã Flatpak không hợp lệ: {package}");
                return 2;
            }
            println!("PROGRESS:15");
            let _ = run_stream(
                "flatpak",
                &[
                    "remote-add",
                    "--user",
                    "--if-not-exists",
                    "flathub",
                    "https://dl.flathub.org/repo/flathub.flatpakrepo",
                ],
            );
            println!("PROGRESS:35");
            let code = run_stream(
                "flatpak",
                &["install", "--user", "-y", "--", "flathub", package],
            );
            if code == 0 {
                if let Some(ref ic) = squircle_icon {
                    override_system_desktop_icon(package, id, ic);
                }
                println!("PROGRESS:100");
            }
            code
        }
        other => {
            eprintln!("Nguồn không hỗ trợ: {other}");
            2
        }
    }
}

fn cmd_remove(args: &[String]) -> i32 {
    if args.len() < 3 {
        eprintln!("Thiếu tham số remove");
        return 2;
    }
    let source = &args[0];
    let id = &args[1];
    let package = &args[2];

    match source.as_str() {
        "webapp" => {
            let path = webapp_desktop_path(id);
            if path.exists() {
                if let Err(e) = fs::remove_file(&path) {
                    eprintln!("Không thể gỡ lối tắt: {e}");
                    return 1;
                }
                println!("Đã gỡ ứng dụng {id}.");
                0
            } else {
                eprintln!("Không tìm thấy lối tắt để gỡ.");
                1
            }
        }
        "apt" => {
            if !sanitize_pkg_name(package) {
                eprintln!("Tên gói không hợp lệ: {package}");
                return 2;
            }
            let sh_cmd = format!("apt-get remove -y -- {package} && apt-get autoremove -y");
            run_stream("pkexec", &["bash", "-c", &sh_cmd])
        }
        "flatpak" => {
            if !sanitize_pkg_name(package) {
                eprintln!("Mã Flatpak không hợp lệ: {package}");
                return 2;
            }
            run_stream("flatpak", &["uninstall", "-y", "--", package])
        }
        other => {
            eprintln!("Nguồn không hỗ trợ: {other}");
            2
        }
    }
}

fn cmd_run_exe(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Thiếu đường dẫn file .exe/.msi");
        return 2;
    }
    let exe_path = PathBuf::from(&args[0]);
    if !exe_path.exists() {
        eprintln!("Không tìm thấy file: {}", exe_path.display());
        return 1;
    }
    let stem = exe_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("winapp")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    let sandbox_name = if stem.is_empty() {
        "winapp".to_string()
    } else {
        stem
    };
    let prefix = home_dir()
        .join(".local/share/typhon-winapps")
        .join(&sandbox_name);
    let _ = fs::create_dir_all(&prefix);

    let has_wine = Command::new("which")
        .arg("wine")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_wine {
        println!("Chưa cài Nhân chạy .exe Typhon (Wine). Hãy bấm Cài đặt mục 'Nhân chạy .exe Typhon' hoặc 'Bottles' ở thẻ Game & Windows!");
        return 1;
    }

    println!(
        "Đang mở {} trong hộp cát riêng: {}",
        exe_path.display(),
        prefix.display()
    );
    println!("(Cô lập hoàn toàn WINEPREFIX — không xung đột với ứng dụng khác hay hệ điều hành)");
    let is_msi = exe_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("msi"))
        .unwrap_or(false);

    let mut cmd = Command::new("wine");
    if is_msi {
        cmd.args(["msiexec", "/i"]).arg(&exe_path);
    } else {
        cmd.arg(&exe_path);
    }
    cmd.env("WINEPREFIX", &prefix)
        .env("WINEDEBUG", "-all")
        .env("WINEESYNC", "1")
        .env("WINEFSYNC", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    match cmd.spawn() {
        Ok(mut child) => {
            if let Some(out) = child.stdout.take() {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    println!("{line}");
                }
            }
            child.wait().ok().and_then(|s| s.code()).unwrap_or(0)
        }
        Err(e) => {
            eprintln!("Không thể chạy file .exe: {e}");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: typhon-pkg-engine <search|install|remove|run-exe> ...");
        std::process::exit(2);
    }
    match args[1].as_str() {
        "search" => {
            let query = args.get(2).map(String::as_str).unwrap_or("");
            let cat = args.get(3).map(String::as_str).unwrap_or("Tất cả");
            cmd_search(query, cat);
        }
        "install" => {
            let code = cmd_install(&args[2..]);
            std::process::exit(code);
        }
        "remove" => {
            let code = cmd_remove(&args[2..]);
            std::process::exit(code);
        }
        "run-exe" => {
            let code = cmd_run_exe(&args[2..]);
            std::process::exit(code);
        }
        _ => {
            eprintln!("Unknown command");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sanitize_pkg_name;

    #[test]
    fn accepts_real_package_names_and_flatpak_ids() {
        for name in [
            "vlc",
            "7zip",
            "g++",
            "libstdc++6",
            "python3.13",
            "libc6:i386",
            "org.videolan.VLC",
        ] {
            assert!(sanitize_pkg_name(name), "{name} should be accepted");
        }
    }

    #[test]
    fn rejects_names_apt_could_read_as_something_else() {
        // A leading '-' is an option; a trailing '-' tells `apt-get install` to remove the package.
        for name in [
            "",
            "-y",
            "--purge",
            "-oDPkg::Pre-Invoke:=id",
            ".hidden",
            "+x",
            "gnome-shell-",
            "a b",
            "a;id",
            "../x",
        ] {
            assert!(!sanitize_pkg_name(name), "{name:?} should be rejected");
        }
    }
}
