use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

const HTTP_PORT: u16 = 5890;
const UDP_PORT: u16 = 5891;

#[derive(Clone)]
struct Config {
    enabled: bool,
    auto_clipboard_cam: bool,
    cam_timeout_secs: u64,
    inbox_dir: PathBuf,
    auto_open_images: bool,
    device_name: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_clipboard_cam: true,
            cam_timeout_secs: 30,
            inbox_dir: home_dir().join("Downloads/AirDrop ByHand"),
            auto_open_images: true,
            device_name: get_hostname(),
        }
    }
}

fn load_config() -> Config {
    let mut cfg = Config::default();
    let path = home_dir().join(".config/typhon/airdrop-byhand.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return cfg;
    };
    // Minimal zero-dep JSON key extractor
    let get_bool = |key: &str| -> Option<bool> {
        let pat = format!("\"{key}\"");
        let pos = text.find(&pat)?;
        let rest = &text[pos + pat.len()..];
        let colon = rest.find(':')?;
        let val = rest[colon + 1..].trim_start();
        if val.starts_with("true") {
            Some(true)
        } else if val.starts_with("false") {
            Some(false)
        } else {
            None
        }
    };
    let get_u64 = |key: &str| -> Option<u64> {
        let pat = format!("\"{key}\"");
        let pos = text.find(&pat)?;
        let rest = &text[pos + pat.len()..];
        let colon = rest.find(':')?;
        let val = rest[colon + 1..].trim_start();
        let digits: String = val.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse().ok()
    };
    let get_str = |key: &str| -> Option<String> {
        let pat = format!("\"{key}\"");
        let pos = text.find(&pat)?;
        let rest = &text[pos + pat.len()..];
        let colon = rest.find(':')?;
        let after = rest[colon + 1..].trim_start();
        let after_q = after.strip_prefix('"')?;
        let end = after_q.find('"')?;
        Some(after_q[..end].to_string())
    };

    if let Some(v) = get_bool("enabled") {
        cfg.enabled = v;
    }
    if let Some(v) = get_bool("auto_clipboard_cam") {
        cfg.auto_clipboard_cam = v;
    }
    if let Some(v) = get_u64("cam_timeout_secs") {
        cfg.cam_timeout_secs = v.clamp(10, 90);
    }
    if let Some(v) = get_bool("auto_open_images") {
        cfg.auto_open_images = v;
    }
    if let Some(v) = get_str("inbox_dir") {
        if !v.is_empty() {
            cfg.inbox_dir = PathBuf::from(v.replace("~", &home_dir().to_string_lossy()));
        }
    }
    if let Some(v) = get_str("device_name") {
        if !v.is_empty() {
            cfg.device_name = v;
        }
    }
    cfg
}

struct AppState {
    mode: String, // "idle" | "waiting_receive" | "sending"
    pending_kind: Option<String>,
    pending_files: Vec<PathBuf>,
    pending_url: Option<String>,
    transfer_now: bool,
    ignore_clip_until: Instant,
    preserve_fx_until: Instant,
    cam_child: Option<Child>,
    cam_seq: u64,
}

impl AppState {
    fn new() -> Self {
        Self {
            mode: "idle".into(),
            pending_kind: None,
            pending_files: Vec::new(),
            pending_url: None,
            transfer_now: false,
            ignore_clip_until: Instant::now(),
            preserve_fx_until: Instant::now(),
            cam_child: None,
            cam_seq: 0,
        }
    }
}

fn home_dir() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

fn pc_inbox(cfg: &Config) -> PathBuf {
    let _ = fs::create_dir_all(&cfg.inbox_dir);
    cfg.inbox_dir.clone()
}

fn unique_dest_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for i in 1..9999 {
        let p = dir.join(format!("{stem} ({i}){ext}"));
        if !p.exists() {
            return p;
        }
    }
    candidate
}

fn fx_path() -> PathBuf {
    let rt = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".into());
    PathBuf::from(rt).join("isle-airshare-fx")
}

fn set_island_fx(mode: &str) {
    let _ = fs::write(fx_path(), mode);
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn get_local_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".into()
}

fn get_hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "Typhon".into())
}

fn get_adb_device() -> Option<String> {
    let out = Command::new("adb").arg("devices").stderr(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 && parts[1] == "device" {
            return Some(parts[0].to_string());
        }
    }
    None
}

fn read_clipboard_raw() -> String {
    for args in [
        &["--no-newline", "--type", "text/uri-list"][..],
        &["--no-newline"][..],
    ] {
        if let Ok(out) = Command::new("wl-paste").args(args).stderr(Stdio::null()).output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return s;
                }
            }
        }
    }
    String::new()
}

fn is_http_url(s: &str) -> bool {
    let low = s.to_ascii_lowercase();
    (low.starts_with("http://") || low.starts_with("https://")) && !s.contains(char::is_whitespace)
}

fn get_clipboard_payload() -> (Option<String>, Vec<PathBuf>, Option<String>) {
    let raw = read_clipboard_raw();
    if !raw.is_empty() {
        let lines: Vec<&str> = raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        if lines.len() == 1 && is_http_url(lines[0]) {
            return (Some("url".into()), Vec::new(), Some(lines[0].to_string()));
        }
        let mut files = Vec::new();
        for ln in lines {
            let p_str = if let Some(rest) = ln.strip_prefix("file://") {
                url_decode(rest)
            } else {
                ln.to_string()
            };
            let p = PathBuf::from(p_str);
            if p.is_file() {
                files.push(p);
            }
        }
        if !files.is_empty() {
            return (Some("files".into()), files, None);
        }
    }
    let dl = home_dir().join("Downloads");
    if let Ok(entries) = fs::read_dir(dl) {
        let mut newest: Option<(SystemTime, PathBuf)> = None;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if name.starts_with('.') {
                        continue;
                    }
                }
                if let Ok(mt) = entry.metadata().and_then(|m| m.modified()) {
                    if newest.as_ref().map_or(true, |(t, _)| mt > *t) {
                        newest = Some((mt, p));
                    }
                }
            }
        }
        if let Some((_, p)) = newest {
            return (Some("files".into()), vec![p], None);
        }
    }
    (None, Vec::new(), None)
}

fn resolve_cam_worker() -> Option<(PathBuf, PathBuf)> {
    let candidates = [
        (
            PathBuf::from("/usr/share/typhon/airdrop-byhand/.venv/bin/python"),
            PathBuf::from("/usr/share/typhon/airdrop-byhand/airdrop-cam.py"),
        ),
        (
            home_dir().join(".local/share/typhon/airdrop-byhand/.venv/bin/python"),
            home_dir().join(".local/share/typhon/airdrop-byhand/airdrop-cam.py"),
        ),
        (
            home_dir().join(".gemini/antigravity/scratch/isle-airshare/.venv/bin/python"),
            home_dir().join(".gemini/antigravity/scratch/isle-airshare/airdrop-cam.py"),
        ),
    ];
    candidates.into_iter().find(|(py, sc)| py.exists() && sc.exists())
}

fn stop_cam_locked(st: &mut AppState) {
    if let Some(mut child) = st.cam_child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn spawn_cam_locked(st: &mut AppState, mode: &str, timeout_secs: u64) {
    stop_cam_locked(st);
    st.cam_seq += 1;
    let Some((venv_py, cam_script)) = resolve_cam_worker() else {
        return;
    };
    if let Ok(child) = Command::new(venv_py)
        .arg(cam_script)
        .arg(mode)
        .arg(timeout_secs.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        st.cam_child = Some(child);
    }
}

fn wake_phone_hidden_cam(kind: Option<&str>, url: Option<&str>) {
    let Some(dev) = get_adb_device() else { return };
    let mut cmd = Command::new("adb");
    cmd.args([
        "-s",
        &dev,
        "shell",
        "am",
        "start-foreground-service",
        "-n",
        "vn.typhon.airdrop/.AirDropCamService",
        "--ez",
        "receive_mode",
        "true",
    ]);
    if kind == Some("url") {
        if let Some(u) = url {
            cmd.args(["--es", "pending_url", u]);
        }
    }
    let _ = cmd.stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

fn open_url_on_pc(target: &str) {
    let _ = Command::new("xdg-open")
        .arg(target)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn send_json(stream: &mut TcpStream, code: u16, body: &str) {
    let status = if code == 200 { "200 OK" } else { "400 Bad Request" };
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn handle_client(mut stream: TcpStream, state: Arc<Mutex<AppState>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let target = parts[1];
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    let mut content_length: usize = 0;
    let mut is_chunked = false;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        let low = h.to_ascii_lowercase();
        if let Some(v) = low.strip_prefix("content-length:") {
            content_length = v.trim().parse().unwrap_or(0);
        } else if low.starts_with("transfer-encoding:") && low.contains("chunked") {
            is_chunked = true;
        }
    }

    let cfg = load_config();

    match (method, path) {
        ("GET", "/api/ping") | ("GET", "/api/status") => {
            let st = state.lock().unwrap();
            let files_json: Vec<String> = st
                .pending_files
                .iter()
                .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
                .map(json_escape)
                .collect();
            let kind_json = st.pending_kind.as_deref().map(json_escape).unwrap_or_else(|| "null".into());
            let url_json = st.pending_url.as_deref().map(json_escape).unwrap_or_else(|| "null".into());
            let body = format!(
                "{{\"ok\":true,\"service\":\"AirDrop ByHand\",\"pc\":{},\"ip\":{},\"mode\":{},\"enabled\":{},\"pending_kind\":{},\"pending_files\":[{}],\"pending_url\":{},\"transfer_now\":{}}}",
                json_escape(&cfg.device_name),
                json_escape(&get_local_ip()),
                json_escape(&st.mode),
                cfg.enabled,
                kind_json,
                files_json.join(","),
                url_json,
                st.transfer_now
            );
            send_json(&mut stream, 200, &body);
        }
        ("GET", "/api/ack-url") => {
            {
                let mut st = state.lock().unwrap();
                st.mode = "idle".into();
                st.pending_kind = None;
                st.pending_url = None;
                st.preserve_fx_until = Instant::now() + Duration::from_millis(1600);
                stop_cam_locked(&mut st);
            }
            set_island_fx("done:AirDrop ByHand đã gửi");
            send_json(&mut stream, 200, "{\"ok\":true}");
        }
        ("GET", "/api/download") => {
            let idx: usize = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("index="))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let (pf, is_last) = {
                let st = state.lock().unwrap();
                let pf = st.pending_files.get(idx).cloned();
                let last = idx + 1 >= st.pending_files.len();
                (pf, last)
            };
            let Some(path) = pf.filter(|p| p.is_file()) else {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                return;
            };
            if let Ok(mut f) = File::open(&path) {
                let size = f.metadata().map(|m| m.len()).unwrap_or(0);
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(hdr.as_bytes());
                let mut buf = [0u8; 65536];
                while let Ok(n) = f.read(&mut buf) {
                    if n == 0 || stream.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            }
            if is_last {
                let mut st = state.lock().unwrap();
                st.mode = "idle".into();
                st.pending_kind = None;
                st.pending_files.clear();
                st.preserve_fx_until = Instant::now() + Duration::from_millis(1600);
                stop_cam_locked(&mut st);
                set_island_fx("done:AirDrop ByHand đã gửi");
            }
        }
        ("POST", "/api/phone-fist") => {
            if !cfg.enabled {
                send_json(&mut stream, 200, "{\"ok\":false,\"disabled\":true}");
                return;
            }
            let mut st = state.lock().unwrap();
            st.mode = "waiting_receive".into();
            st.transfer_now = false;
            spawn_cam_locked(&mut st, "waiting_receive", cfg.cam_timeout_secs);
            send_json(&mut stream, 200, "{\"ok\":true}");
        }
        ("POST", "/api/pc-start-send") => {
            if !cfg.enabled {
                send_json(&mut stream, 200, "{\"ok\":false,\"disabled\":true}");
                return;
            }
            let mut st = state.lock().unwrap();
            st.mode = "sending".into();
            st.pending_kind = None;
            st.pending_files.clear();
            st.pending_url = None;
            st.transfer_now = false;
            spawn_cam_locked(&mut st, "sending", cfg.cam_timeout_secs);
            send_json(&mut stream, 200, "{\"ok\":true}");
        }
        ("POST", "/api/pc-stop-cam") => {
            let mut st = state.lock().unwrap();
            st.mode = "idle".into();
            stop_cam_locked(&mut st);
            set_island_fx("off");
            send_json(&mut stream, 200, "{\"ok\":true}");
        }
        ("POST", "/api/cam-event") => {
            let ev = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("ev="))
                .map(url_decode)
                .unwrap_or_default();
            match ev.as_str() {
                "five_receive" => {
                    let mut st = state.lock().unwrap();
                    st.transfer_now = true;
                    st.mode = "idle".into();
                    st.preserve_fx_until = Instant::now() + Duration::from_millis(1800);
                    set_island_fx("done:AirDrop ByHand đã nhận");
                }
                "five_send" => {
                    set_island_fx("armed");
                    let (kind, files, u) = get_clipboard_payload();
                    if let Some(ref k) = kind {
                        let mut st = state.lock().unwrap();
                        st.pending_kind = Some(k.clone());
                        st.pending_files = files;
                        st.pending_url = u.clone();
                        drop(st);
                        wake_phone_hidden_cam(Some(k.as_str()), u.as_deref());
                    }
                }
                "fist_send" => {
                    let (kind, files, u) = get_clipboard_payload();
                    if let Some(ref k) = kind {
                        let mut st = state.lock().unwrap();
                        st.pending_kind = Some(k.clone());
                        st.pending_files = files;
                        st.pending_url = u.clone();
                        st.preserve_fx_until = Instant::now() + Duration::from_millis(1800);
                        drop(st);
                        set_island_fx("fist");
                        wake_phone_hidden_cam(Some(k.as_str()), u.as_deref());
                    } else {
                        set_island_fx("off");
                    }
                }
                "off" => {
                    let mut st = state.lock().unwrap();
                    if st.mode != "sending" || (st.pending_files.is_empty() && st.pending_url.is_none()) {
                        st.mode = "idle".into();
                    }
                    // Bug fix: do NOT wipe out fresh done/fist animations on Dynamic Island!
                    if Instant::now() >= st.preserve_fx_until {
                        set_island_fx("off");
                    }
                }
                _ => {}
            }
            send_json(&mut stream, 200, "{\"ok\":true}");
        }
        ("POST", "/api/open-url") => {
            let mut url = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("url="))
                .map(url_decode)
                .unwrap_or_default();
            if url.is_empty() && content_length > 0 && content_length < 8192 {
                let mut buf = vec![0u8; content_length];
                if reader.read_exact(&mut buf).is_ok() {
                    url = String::from_utf8_lossy(&buf).trim().to_string();
                }
            }
            if is_http_url(&url) {
                open_url_on_pc(&url);
                let mut st = state.lock().unwrap();
                st.mode = "idle".into();
                st.transfer_now = false;
                st.preserve_fx_until = Instant::now() + Duration::from_millis(1800);
                stop_cam_locked(&mut st);
                set_island_fx("done:AirDrop ByHand đã nhận");
                send_json(&mut stream, 200, &format!("{{\"ok\":true,\"url\":{}}}", json_escape(&url)));
            } else {
                send_json(&mut stream, 400, "{\"ok\":false}");
            }
        }
        ("POST", "/api/upload") => {
            let raw_name = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("name="))
                .map(url_decode)
                .unwrap_or_else(|| "airdrop_file".into());
            let safe_name = Path::new(&raw_name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("airdrop_file")
                .to_string();
            let dest = unique_dest_path(&pc_inbox(&cfg), &safe_name);
            if let Ok(mut out) = File::create(&dest) {
                if is_chunked {
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            break;
                        }
                        let hex = line.trim().split(';').next().unwrap_or("0");
                        let chunk_size = usize::from_str_radix(hex, 16).unwrap_or(0);
                        if chunk_size == 0 {
                            let mut crlf = String::new();
                            let _ = reader.read_line(&mut crlf);
                            break;
                        }
                        let mut buf = vec![0u8; chunk_size];
                        if reader.read_exact(&mut buf).is_err() {
                            break;
                        }
                        let _ = out.write_all(&buf);
                        let mut crlf = String::new();
                        let _ = reader.read_line(&mut crlf);
                    }
                } else if content_length > 0 {
                    let mut rem = content_length;
                    let mut buf = [0u8; 65536];
                    while rem > 0 {
                        let to_read = rem.min(buf.len());
                        match reader.read(&mut buf[..to_read]) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                let _ = out.write_all(&buf[..n]);
                                rem -= n;
                            }
                        }
                    }
                }
            }
            {
                let mut st = state.lock().unwrap();
                st.ignore_clip_until = Instant::now() + Duration::from_secs(3);
                st.preserve_fx_until = Instant::now() + Duration::from_millis(1800);
                st.mode = "idle".into();
                st.transfer_now = false;
                stop_cam_locked(&mut st);
            }
            let _ = Command::new("wl-copy")
                .arg(format!("file://{}", dest.display()))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if cfg.auto_open_images {
                if let Some(ext) = dest.extension().and_then(|e| e.to_str()) {
                    let low = ext.to_ascii_lowercase();
                    if matches!(low.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
                        open_url_on_pc(&dest.to_string_lossy());
                    }
                }
            }
            set_island_fx("done:AirDrop ByHand đã nhận");
            send_json(
                &mut stream,
                200,
                &format!("{{\"ok\":true,\"file\":{}}}", json_escape(&dest.file_name().unwrap_or_default().to_string_lossy())),
            );
        }
        _ => {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        }
    }
}

fn main() {
    let state = Arc::new(Mutex::new(AppState::new()));

    // UDP LAN Discovery responder (supports AirDrop ByHand + legacy Typhon/Isle clients)
    thread::spawn(|| {
        if let Ok(sock) = UdpSocket::bind(("0.0.0.0", UDP_PORT)) {
            let mut buf = [0u8; 256];
            loop {
                if let Ok((n, addr)) = sock.recv_from(&mut buf) {
                    let data = &buf[..n];
                    if data.windows(22).any(|w| w == b"AIRDROP_BYHAND_DISCOVE")
                        || data.windows(23).any(|w| w == b"TYPHON_AIRDROP_DISCOVER")
                        || data.windows(22).any(|w| w == b"ISLE_AIRSHARE_DISCOVER")
                    {
                        let cfg = load_config();
                        if !cfg.enabled {
                            continue;
                        }
                        let resp = format!(
                            "{{\"host\":{},\"port\":{HTTP_PORT},\"name\":{},\"service\":\"AirDrop ByHand\"}}",
                            json_escape(&get_local_ip()),
                            json_escape(&cfg.device_name)
                        );
                        let _ = sock.send_to(resp.as_bytes(), addr);
                    }
                }
            }
        }
    });

    // ADB reverse loop
    thread::spawn(|| loop {
        if let Some(dev) = get_adb_device() {
            let _ = Command::new("adb")
                .args(["-s", &dev, "reverse", &format!("tcp:{HTTP_PORT}"), &format!("tcp:{HTTP_PORT}")])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        thread::sleep(Duration::from_secs(8));
    });

    // Clipboard watcher loop (respects live settings!)
    let clip_state = Arc::clone(&state);
    thread::spawn(move || {
        let mut last = read_clipboard_raw();
        loop {
            thread::sleep(Duration::from_millis(550));
            let cfg = load_config();
            if !cfg.enabled || !cfg.auto_clipboard_cam {
                continue;
            }
            let cur = read_clipboard_raw();
            if cur.is_empty() || cur == last {
                continue;
            }
            last = cur.clone();
            let first = cur.lines().next().unwrap_or("").trim();
            let is_file = first.starts_with("file://") || Path::new(first).is_file();
            if !is_http_url(first) && !is_file {
                continue;
            }
            let mut st = clip_state.lock().unwrap();
            if Instant::now() < st.ignore_clip_until || st.mode == "waiting_receive" {
                continue;
            }
            st.mode = "sending".into();
            st.pending_kind = None;
            st.pending_files.clear();
            st.pending_url = None;
            st.transfer_now = false;
            spawn_cam_locked(&mut st, "sending", cfg.cam_timeout_secs);
        }
    });

    let listener = TcpListener::bind(("0.0.0.0", HTTP_PORT)).expect("bind 5890");
    for stream in listener.incoming().flatten() {
        let st = Arc::clone(&state);
        thread::spawn(move || handle_client(stream, st));
    }
}
