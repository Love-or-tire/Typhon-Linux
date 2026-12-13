mod dbus;
mod share;
mod store;

use share::Payload;
use std::collections::HashMap;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use store::Store;

const HTTP_PORT: u16 = 5890;
const UDP_PORT: u16 = 5891;

// Hardening limits.
const MAX_CONNECTIONS: usize = 48;
const MAX_HEADER_LINE: usize = 8192;
const MAX_HEADERS: usize = 64;
// A peer that presented a valid pair key stays trusted (by IP) for this long.
// The current Android app only sends `key=` on /api/phone-fist and /api/pair,
// so later calls (upload, download, ack, wait-release) are matched by IP.
const TRUST_TTL: Duration = Duration::from_secs(30 * 60);
// Names with "isle" or "AirDrop" below are what the phone app sends and expects; renaming them
// would break it.
// Android component that actually exists in ShareByHand.apk (package
// vn.typhon.airdrop, classes in vn.isle.connect). The old ".AirDropCamService"
// short form resolved to vn.typhon.airdrop.AirDropCamService, which does not exist.
const PHONE_CAM_SERVICE: &str = "vn.typhon.airdrop/vn.isle.connect.AirDropCamService";

static ACTIVE_CONNS: AtomicUsize = AtomicUsize::new(0);
static PAIRING_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
struct Config {
    enabled: bool,
    auto_clipboard_cam: bool,
    cam_timeout_secs: u64,
    inbox_dir: PathBuf,
    auto_open_images: bool,
    device_name: String,
    // false = listen on 127.0.0.1 only (USB/ADB still works). Read at startup.
    lan_enabled: bool,
    // true = LAN peers must pair (with on-screen confirmation) before they can
    // upload, download, open URLs or trigger the camera.
    require_pairing: bool,
    max_upload_mb: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_clipboard_cam: true,
            cam_timeout_secs: 30,
            inbox_dir: default_inbox(),
            auto_open_images: true,
            device_name: get_hostname(),
            lan_enabled: true,
            require_pairing: true,
            max_upload_mb: 4096,
        }
    }
}

/// Files already received stay where they are.
fn default_inbox() -> PathBuf {
    let old = home_dir().join("Downloads/AirDrop ByHand");
    if old.is_dir() {
        old
    } else {
        home_dir().join("Downloads/ShareByHand")
    }
}

fn store() -> Store {
    Store::at_home(&home_dir())
}

fn load_config(path: &Path) -> Config {
    let mut cfg = Config::default();
    let Ok(text) = fs::read_to_string(path) else {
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
    if let Some(v) = get_bool("lan_enabled") {
        cfg.lan_enabled = v;
    }
    if let Some(v) = get_bool("require_pairing") {
        cfg.require_pairing = v;
    }
    if let Some(v) = get_u64("max_upload_mb") {
        cfg.max_upload_mb = v.clamp(1, 65536);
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
    // LAN peers that recently proved a valid pair key -> trust expiry.
    trusted: HashMap<IpAddr, Instant>,
    // (peer, phone key) the local user approved in the dialog -> approval expiry.
    // Needed because the Android app gives up on /api/pair after ~2 s, long
    // before a human answers; its next /api/pair call collects the key.
    pair_approved: HashMap<(IpAddr, String), Instant>,
    // The phone whose request is on screen, until the dialog or Settings answers.
    pair_pending: Option<(IpAddr, String)>,
    /// Refused a moment ago: the client's next retry must not raise the dialog again.
    pair_rejected: HashMap<(IpAddr, String), Instant>,
    // Picked from a menu; a send gesture offers this instead of the clipboard.
    shared: Option<Payload>,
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
            trusted: HashMap::new(),
            pair_approved: HashMap::new(),
            pair_pending: None,
            pair_rejected: HashMap::new(),
            shared: None,
        }
    }
}

// ---------- Peer classification and pairing ----------

fn is_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|m| m.is_loopback()),
    }
}

/// Only answer peers on a local network (RFC1918, link-local, loopback, ULA).
fn is_lan_source(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        IpAddr::V6(v6) => {
            if let Some(m) = v6.to_ipv4_mapped() {
                return m.is_private() || m.is_link_local() || m.is_loopback();
            }
            let s0 = v6.segments()[0];
            v6.is_loopback() || (s0 & 0xfe00) == 0xfc00 || (s0 & 0xffc0) == 0xfe80
        }
    }
}

// ---------- Public networks (SEC1) ----------

/// Connection UUID of the device that holds `ip`, read from
/// `nmcli -t -f GENERAL.CON-UUID,IP4.ADDRESS,IP6.ADDRESS device show`.
fn uuid_for_ip(device_show: &str, ip: IpAddr) -> Option<&str> {
    let mut uuid = "";
    for line in device_show.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key == "GENERAL.CON-UUID" {
            uuid = value;
        } else if key.starts_with("IP")
            && value.split('/').next().and_then(|a| a.parse().ok()) == Some(ip)
        {
            return Some(uuid).filter(|u| !u.is_empty());
        }
    }
    None
}

fn nmcli(args: &[&str]) -> Option<String> {
    let out = Command::new("nmcli").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// True if the network behind our address `local` has NetworkManager zone "public".
/// Networks with no zone, and machines without NetworkManager, count as private.
fn on_public_network(local: IpAddr) -> bool {
    // Phones poll often, so keep the last answer for a few seconds.
    static LAST: Mutex<Option<(IpAddr, Instant, bool)>> = Mutex::new(None);
    if let Some((ip, at, public)) = *LAST.lock().unwrap() {
        if ip == local && at.elapsed() < Duration::from_secs(5) {
            return public;
        }
    }
    let public = nmcli(&[
        "-t",
        "-f",
        "GENERAL.CON-UUID,IP4.ADDRESS,IP6.ADDRESS",
        "device",
        "show",
    ])
    .and_then(|devices| uuid_for_ip(&devices, local).map(str::to_owned))
    .and_then(|uuid| nmcli(&["-g", "connection.zone", "connection", "show", &uuid]))
    .is_some_and(|zone| zone.trim() == "public");
    *LAST.lock().unwrap() = Some((local, Instant::now(), public));
    public
}

/// Pair keys issued by this PC. One record per line; the first
/// whitespace-separated token is the key, the rest is informational.
fn load_pair_keys() -> Vec<String> {
    let Ok(text) = fs::read_to_string(store().pairs) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|k| k.len() >= 16)
        .map(str::to_string)
        .collect()
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn is_valid_pair_key(key: &str) -> bool {
    !key.is_empty()
        && load_pair_keys()
            .iter()
            .any(|k| ct_eq(k.as_bytes(), key.as_bytes()))
}

fn random_hex(nbytes: usize) -> Option<String> {
    let mut buf = vec![0u8; nbytes];
    File::open("/dev/urandom").ok()?.read_exact(&mut buf).ok()?;
    Some(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn store_pair_key(key: &str, phone_key: &str, ip: IpAddr) -> io::Result<()> {
    let path = store().pairs;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let now = store::now();
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&path)?;
    writeln!(f, "{key}\t{phone_key}\t{ip}\t{now}")
}

/// Keep only characters that are safe to show in a dialog / store in a file.
fn sanitize_token(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(max)
        .collect()
}

/// Ask the local user to approve a pairing request. Without a working
/// dialog the request is refused (fail closed).
fn confirm_pairing(ip: IpAddr, phone_key: &str) -> bool {
    let text = format!(
        "Thiết bị {ip} (mã {phone_key}) muốn ghép đôi ShareByHand với máy này.\n\n\
         Chỉ cho phép nếu đó là điện thoại của bạn. Sau khi ghép, thiết bị này có thể gửi tệp/liên kết sang máy."
    );
    Command::new("zenity")
        .args([
            "--question",
            "--no-markup",
            "--title=ShareByHand",
            "--ok-label=Cho phép",
            "--cancel-label=Từ chối",
            "--timeout=30",
        ])
        .arg(format!("--text={text}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn query_param(query: &str, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix(prefix.as_str()))
        .map(url_decode)
}

fn home_dir() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

fn pc_inbox(cfg: &Config) -> PathBuf {
    let _ = fs::create_dir_all(&cfg.inbox_dir);
    cfg.inbox_dir.clone()
}

/// Turn a peer-supplied file name into a single safe path component:
/// no directory separators, no control characters, no leading dots
/// (no hidden files, no ".."), bounded length.
fn sanitize_filename(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim().trim_start_matches('.').trim();
    let mut out = String::new();
    for ch in trimmed.chars() {
        if out.len() + ch.len_utf8() > 180 {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "airdrop_file".into()
    } else {
        out
    }
}

/// Atomically create a new file in `dir` (never overwrites, never follows an
/// existing symlink), adding " (n)" before the extension on collision.
fn create_unique(dir: &Path, filename: &str) -> io::Result<(PathBuf, File)> {
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file")
        .to_string();
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for i in 0..10000 {
        let p = if i == 0 {
            dir.join(filename)
        } else {
            dir.join(format!("{stem} ({i}){ext}"))
        };
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&p)
        {
            Ok(f) => return Ok((p, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free file name",
    ))
}

fn read_line_limited<R: BufRead>(r: &mut R, buf: &mut String, max: usize) -> io::Result<usize> {
    r.take(max as u64).read_line(buf)
}

/// Read a request body into `out`, enforcing `max` bytes.
/// Returns the number of bytes written or a short error code.
fn receive_body<R: BufRead>(
    reader: &mut R,
    out: &mut File,
    is_chunked: bool,
    content_length: Option<u64>,
    max: u64,
) -> Result<u64, &'static str> {
    let mut buf = [0u8; 65536];
    let mut total: u64 = 0;
    let mut copy_exact =
        |reader: &mut R, mut n: u64, total: &mut u64| -> Result<(), &'static str> {
            while n > 0 {
                let want = n.min(buf.len() as u64) as usize;
                match reader.read(&mut buf[..want]) {
                    Ok(0) | Err(_) => return Err("incomplete"),
                    Ok(got) => {
                        out.write_all(&buf[..got]).map_err(|_| "write_failed")?;
                        n -= got as u64;
                        *total += got as u64;
                    }
                }
            }
            Ok(())
        };
    if is_chunked {
        loop {
            let mut line = String::new();
            if read_line_limited(reader, &mut line, 128).unwrap_or(0) == 0 {
                return Err("incomplete");
            }
            let hex = line.trim().split(';').next().unwrap_or("");
            let size = u64::from_str_radix(hex, 16).map_err(|_| "bad_chunk")?;
            if size == 0 {
                // Skip optional trailers up to the terminating empty line.
                for _ in 0..MAX_HEADERS {
                    let mut t = String::new();
                    if read_line_limited(reader, &mut t, MAX_HEADER_LINE).unwrap_or(0) == 0
                        || t == "\r\n"
                        || t == "\n"
                    {
                        break;
                    }
                }
                return Ok(total);
            }
            if total.saturating_add(size) > max {
                return Err("too_large");
            }
            copy_exact(reader, size, &mut total)?;
            let mut crlf = String::new();
            let _ = read_line_limited(reader, &mut crlf, 4);
        }
    }
    match content_length {
        Some(len) if len > max => Err("too_large"),
        Some(len) => {
            copy_exact(reader, len, &mut total)?;
            Ok(total)
        }
        None => Err("length_required"),
    }
}

fn fx_path() -> PathBuf {
    let rt = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".into());
    PathBuf::from(rt).join("isle-airshare-fx")
}

fn set_fx(mode: &str) {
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

/// Local address of the interface that routes to `peer`. Unlike
/// get_local_ip() this also works on networks without a default route
/// (phone hotspot without internet), where 8.8.8.8 is unreachable.
fn local_ip_for(peer: IpAddr) -> String {
    let bind: SocketAddr = match peer {
        IpAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        IpAddr::V6(_) => (std::net::Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    if let Ok(sock) = UdpSocket::bind(bind) {
        if sock.connect((peer, 9)).is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    get_local_ip()
}

fn get_hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "Typhon".into())
}

fn get_adb_device() -> Option<String> {
    let out = Command::new("adb")
        .arg("devices")
        .stderr(Stdio::null())
        .output()
        .ok()?;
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
        if let Ok(out) = Command::new("wl-paste")
            .args(args)
            .stderr(Stdio::null())
            .output()
        {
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
    // Fallback: newest file in ~/Downloads, but only if it is fresh. Offering
    // an arbitrary old download would silently send a file the user never chose.
    let fresh_after = SystemTime::now()
        .checked_sub(Duration::from_secs(10 * 60))
        .unwrap_or(UNIX_EPOCH);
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
                    if mt < fresh_after {
                        continue;
                    }
                    if newest.as_ref().is_none_or(|(t, _)| mt > *t) {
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
        // The 1.0.0 ISO ships the script but no .venv; fall back to the system
        // interpreter. The worker reports "off" and exits if mediapipe/cv2 are
        // missing, so this never leaves the UI stuck.
        (
            PathBuf::from("/usr/bin/python3"),
            PathBuf::from("/usr/share/typhon/airdrop-byhand/airdrop-cam.py"),
        ),
    ];
    candidates
        .into_iter()
        .find(|(py, sc)| py.exists() && sc.exists())
}

fn stop_cam_locked(st: &mut AppState) {
    if let Some(mut child) = st.cam_child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Returns false when no camera worker could be started.
fn spawn_cam_locked(st: &mut AppState, mode: &str, timeout_secs: u64) -> bool {
    stop_cam_locked(st);
    st.cam_seq += 1;
    let Some((py, cam_script)) = resolve_cam_worker() else {
        eprintln!("sharebyhand: no camera worker (airdrop-cam.py + python) found");
        return false;
    };
    match Command::new(py)
        .arg(cam_script)
        .arg(mode)
        .arg(timeout_secs.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(child) => {
            st.cam_child = Some(child);
            true
        }
        Err(e) => {
            eprintln!("sharebyhand: cannot start camera worker: {e}");
            false
        }
    }
}

/// The menu choice if there is one, else the clipboard.
fn outgoing(state: &Mutex<AppState>) -> (Option<String>, Vec<PathBuf>, Option<String>) {
    let shared = state.lock().unwrap().shared.clone();
    match shared {
        Some(Payload::Url(url)) => (Some("url".into()), Vec::new(), Some(url)),
        Some(Payload::Files(files)) => (Some("files".into()), files, None),
        None => get_clipboard_payload(),
    }
}

/// Starts a share picked from a menu. With a camera the user confirms by gesture; without one
/// the paired phone is offered the payload at once. Returns whether the camera is waiting.
fn start_share(state: &Mutex<AppState>, payload: Payload, timeout_secs: u64) -> bool {
    let camera = {
        let mut st = state.lock().unwrap();
        st.mode = "sending".into();
        st.pending_kind = None;
        st.pending_files.clear();
        st.pending_url = None;
        st.transfer_now = false;
        st.shared = Some(payload);
        spawn_cam_locked(&mut st, "sending", timeout_secs)
    };
    if !camera {
        let (kind, files, url) = outgoing(state);
        {
            let mut st = state.lock().unwrap();
            st.pending_kind = kind.clone();
            st.pending_files = files;
            st.pending_url = url.clone();
        }
        set_fx("armed");
        wake_phone_hidden_cam(kind.as_deref(), url.as_deref());
    }
    camera
}

/// Quote a string for the remote `sh` that `adb shell` runs. adb joins its
/// arguments with spaces, so an unquoted URL such as `https://x/$(id)` or
/// `https://x/a;reboot` would be executed on the phone.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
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
        PHONE_CAM_SERVICE,
        "--ez",
        "receive_mode",
        "true",
    ]);
    if kind == Some("url") {
        if let Some(u) = url {
            cmd.args(["--es".to_string(), "pending_url".to_string(), sh_quote(u)]);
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
    let status = match code {
        200 => "200 OK",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        411 => "411 Length Required",
        413 => "413 Payload Too Large",
        429 => "429 Too Many Requests",
        500 => "500 Internal Server Error",
        _ => "400 Bad Request",
    };
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

impl AppState {
    fn answer_pair(&mut self, id: (IpAddr, String), allow: bool) {
        let (list, secs) = if allow {
            (&mut self.pair_approved, 300)
        } else {
            (&mut self.pair_rejected, 30)
        };
        list.insert(id, Instant::now() + Duration::from_secs(secs));
    }
}

fn handle_client(mut stream: TcpStream, state: Arc<Mutex<AppState>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let Ok(peer) = stream.peer_addr().map(|a| a.ip()) else {
        return;
    };
    if !is_lan_source(peer) {
        // Never serve hosts outside the local network.
        return;
    }
    // Loopback (local tools, phone over USB) is not a network, so it is always served.
    if !is_loopback(peer) && stream.local_addr().is_ok_and(|a| on_public_network(a.ip())) {
        return;
    }
    let served_ip = stream
        .local_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| get_local_ip());

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut req_line = String::new();
    if read_line_limited(&mut reader, &mut req_line, MAX_HEADER_LINE).unwrap_or(0) == 0
        || !req_line.ends_with('\n')
    {
        return;
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let target = parts[1];
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    let mut content_length: Option<u64> = None;
    let mut is_chunked = false;
    let mut headers_ok = false;
    for _ in 0..MAX_HEADERS {
        let mut h = String::new();
        let n = read_line_limited(&mut reader, &mut h, MAX_HEADER_LINE).unwrap_or(0);
        if n == 0 || !h.ends_with('\n') {
            break;
        }
        if h == "\r\n" || h == "\n" {
            headers_ok = true;
            break;
        }
        let low = h.to_ascii_lowercase();
        if let Some(v) = low.strip_prefix("content-length:") {
            content_length = v.trim().parse().ok();
        } else if low.starts_with("transfer-encoding:") && low.contains("chunked") {
            is_chunked = true;
        }
    }
    if !headers_ok {
        send_json(&mut stream, 400, "{\"ok\":false,\"error\":\"bad_headers\"}");
        return;
    }

    let cfg = load_config(&store().config);

    // ---- Authorization ----
    // loopback: local tools, the camera worker and the phone over USB (adb reverse).
    // LAN: must present / have recently presented a pair key (unless disabled).
    let local = is_loopback(peer);
    let key = query_param(query, "key").unwrap_or_default();
    if !local && !key.is_empty() && path != "/api/pair" {
        if is_valid_pair_key(&key) {
            state
                .lock()
                .unwrap()
                .trusted
                .insert(peer, Instant::now() + TRUST_TTL);
        } else {
            send_json(&mut stream, 403, "{\"ok\":false,\"error\":\"unpaired\"}");
            return;
        }
    }
    let trusted = local || !cfg.require_pairing || {
        let mut st = state.lock().unwrap();
        let now = Instant::now();
        st.trusted.retain(|_, exp| *exp > now);
        st.trusted.contains_key(&peer)
    };
    let public_path = matches!(
        (method, path),
        ("GET", "/api/ping") | ("GET", "/api/status") | ("POST", "/api/pair")
    );
    let local_only_path = matches!(
        path,
        "/api/pc-start-send" | "/api/pc-stop-cam" | "/api/cam-event"
    );
    if (local_only_path && !local) || (!public_path && !trusted) {
        send_json(&mut stream, 403, "{\"ok\":false,\"error\":\"unpaired\"}");
        return;
    }

    match (method, path) {
        ("POST", "/api/pair") => {
            if !cfg.enabled {
                send_json(&mut stream, 200, "{\"ok\":false,\"disabled\":true}");
                return;
            }
            let phone_key = sanitize_token(&key, 64);
            if phone_key.is_empty() {
                send_json(&mut stream, 400, "{\"ok\":false,\"error\":\"missing_key\"}");
                return;
            }
            let id = (peer, phone_key.clone());
            let pre_approved = {
                let mut st = state.lock().unwrap();
                let now = Instant::now();
                st.pair_approved.retain(|_, exp| *exp > now);
                st.pair_rejected.retain(|_, exp| *exp > now);
                if st.pair_rejected.contains_key(&id) {
                    drop(st);
                    send_json(&mut stream, 403, "{\"ok\":false,\"error\":\"rejected\"}");
                    return;
                }
                st.pair_approved.remove(&id).is_some()
            };
            if !pre_approved {
                // One confirmation dialog at a time; stops a LAN host from flooding dialogs.
                if PAIRING_IN_PROGRESS.swap(true, Ordering::SeqCst) {
                    send_json(&mut stream, 429, "{\"ok\":false,\"error\":\"busy\"}");
                    return;
                }
                // The dialog runs on its own thread: the phone's request times out
                // after ~2 s, so an approval is remembered for its next attempt.
                let (tx, rx) = std::sync::mpsc::channel();
                let st2 = Arc::clone(&state);
                let id2 = id.clone();
                state.lock().unwrap().pair_pending = Some(id.clone());
                thread::spawn(move || {
                    let ok = confirm_pairing(id2.0, &id2.1);
                    {
                        let mut st = st2.lock().unwrap();
                        if st.pair_pending.take_if(|p| *p == id2).is_some() {
                            st.answer_pair(id2, ok);
                        }
                    }
                    PAIRING_IN_PROGRESS.store(false, Ordering::SeqCst);
                    let _ = tx.send(ok);
                });
                match rx.recv_timeout(Duration::from_millis(1500)) {
                    Ok(true) => {
                        state.lock().unwrap().pair_approved.remove(&id);
                    }
                    Ok(false) => {
                        send_json(&mut stream, 403, "{\"ok\":false,\"error\":\"rejected\"}");
                        return;
                    }
                    Err(_) => {
                        send_json(
                            &mut stream,
                            403,
                            "{\"ok\":false,\"error\":\"pending_confirmation\"}",
                        );
                        return;
                    }
                }
            }
            let Some(pair_key) = random_hex(16) else {
                send_json(&mut stream, 500, "{\"ok\":false,\"error\":\"rng\"}");
                return;
            };
            if store_pair_key(&pair_key, &phone_key, peer).is_err() {
                send_json(&mut stream, 500, "{\"ok\":false,\"error\":\"store\"}");
                return;
            }
            state
                .lock()
                .unwrap()
                .trusted
                .insert(peer, Instant::now() + TRUST_TTL);
            let body = format!(
                "{{\"ok\":true,\"pc\":{},\"ip\":{},\"port\":{HTTP_PORT},\"pair_key\":{}}}",
                json_escape(&cfg.device_name),
                json_escape(&served_ip),
                json_escape(&pair_key)
            );
            send_json(&mut stream, 200, &body);
        }
        ("GET", "/api/ping") | ("GET", "/api/status") if !trusted => {
            // Unpaired peers only learn that the service exists (enough for discovery).
            let st = state.lock().unwrap();
            let body = format!(
                "{{\"ok\":true,\"service\":\"AirDrop ByHand\",\"pc\":{},\"ip\":{},\"mode\":{},\"enabled\":{},\"paired\":false,\"pending_kind\":null,\"pending_files\":[],\"pending_url\":null,\"transfer_now\":false}}",
                json_escape(&cfg.device_name),
                json_escape(&served_ip),
                json_escape(&st.mode),
                cfg.enabled
            );
            send_json(&mut stream, 200, &body);
        }
        ("GET", "/api/wait-release") => {
            // Long poll used by the Android AirDropCamService after /api/phone-fist:
            // returns as soon as the PC user shows an open hand (five_receive).
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut now_flag = false;
            while Instant::now() < deadline {
                if state.lock().unwrap().transfer_now {
                    now_flag = true;
                    break;
                }
                thread::sleep(Duration::from_millis(120));
            }
            send_json(
                &mut stream,
                200,
                &format!("{{\"ok\":true,\"transfer_now\":{now_flag}}}"),
            );
        }
        ("GET", "/api/ping") | ("GET", "/api/status") => {
            let st = state.lock().unwrap();
            let files_json: Vec<String> = st
                .pending_files
                .iter()
                .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
                .map(json_escape)
                .collect();
            let kind_json = st
                .pending_kind
                .as_deref()
                .map(json_escape)
                .unwrap_or_else(|| "null".into());
            let url_json = st
                .pending_url
                .as_deref()
                .map(json_escape)
                .unwrap_or_else(|| "null".into());
            let body = format!(
                "{{\"ok\":true,\"service\":\"AirDrop ByHand\",\"pc\":{},\"ip\":{},\"mode\":{},\"enabled\":{},\"pending_kind\":{},\"pending_files\":[{}],\"pending_url\":{},\"transfer_now\":{}}}",
                json_escape(&cfg.device_name),
                json_escape(&served_ip),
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
                st.shared = None;
                st.preserve_fx_until = Instant::now() + Duration::from_millis(1600);
                stop_cam_locked(&mut st);
            }
            set_fx("done:ShareByHand đã gửi");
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
                let mut sent = 0u64;
                while let Ok(n) = f.read(&mut buf) {
                    if n == 0 || stream.write_all(&buf[..n]).is_err() {
                        break;
                    }
                    sent += n as u64;
                }
                if sent == size {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let _ = store().record("sent", &name, sent);
                }
            }
            if is_last {
                let mut st = state.lock().unwrap();
                st.mode = "idle".into();
                st.pending_kind = None;
                st.pending_files.clear();
                st.shared = None;
                st.preserve_fx_until = Instant::now() + Duration::from_millis(1600);
                stop_cam_locked(&mut st);
                set_fx("done:ShareByHand đã gửi");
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
            let cam = spawn_cam_locked(&mut st, "waiting_receive", cfg.cam_timeout_secs);
            if !cam {
                st.mode = "idle".into();
            }
            send_json(
                &mut stream,
                200,
                &format!("{{\"ok\":true,\"camera\":{cam}}}"),
            );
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
            st.shared = None;
            let cam = spawn_cam_locked(&mut st, "sending", cfg.cam_timeout_secs);
            if !cam {
                st.mode = "idle".into();
            }
            send_json(
                &mut stream,
                200,
                &format!("{{\"ok\":true,\"camera\":{cam}}}"),
            );
        }
        ("POST", "/api/pc-stop-cam") => {
            let mut st = state.lock().unwrap();
            st.mode = "idle".into();
            stop_cam_locked(&mut st);
            set_fx("off");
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
                    set_fx("done:ShareByHand đã nhận");
                }
                "five_send" => {
                    set_fx("armed");
                    let (kind, files, u) = outgoing(&state);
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
                    let (kind, files, u) = outgoing(&state);
                    if let Some(ref k) = kind {
                        let mut st = state.lock().unwrap();
                        st.pending_kind = Some(k.clone());
                        st.pending_files = files;
                        st.pending_url = u.clone();
                        st.preserve_fx_until = Instant::now() + Duration::from_millis(1800);
                        drop(st);
                        set_fx("fist");
                        wake_phone_hidden_cam(Some(k.as_str()), u.as_deref());
                    } else {
                        set_fx("off");
                    }
                }
                "off" => {
                    let mut st = state.lock().unwrap();
                    if st.mode != "sending"
                        || (st.pending_files.is_empty() && st.pending_url.is_none())
                    {
                        st.mode = "idle".into();
                        st.shared = None;
                    }
                    // Bug fix: do NOT wipe out fresh done/fist animations on Dynamic Island!
                    if Instant::now() >= st.preserve_fx_until {
                        set_fx("off");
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
            let body_len = content_length.unwrap_or(0) as usize;
            if url.is_empty() && body_len > 0 && body_len < 8192 {
                let mut buf = vec![0u8; body_len];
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
                set_fx("done:ShareByHand đã nhận");
                send_json(
                    &mut stream,
                    200,
                    &format!("{{\"ok\":true,\"url\":{}}}", json_escape(&url)),
                );
            } else {
                send_json(&mut stream, 400, "{\"ok\":false}");
            }
        }
        ("POST", "/api/upload") => {
            if !cfg.enabled {
                send_json(&mut stream, 200, "{\"ok\":false,\"disabled\":true}");
                return;
            }
            let raw_name = query_param(query, "name").unwrap_or_else(|| "airdrop_file".into());
            let safe_name = sanitize_filename(&raw_name);
            let max = cfg.max_upload_mb.saturating_mul(1024 * 1024);
            if !is_chunked && content_length.is_some_and(|l| l > max) {
                send_json(&mut stream, 413, "{\"ok\":false,\"error\":\"too_large\"}");
                return;
            }
            let (dest, mut out) = match create_unique(&pc_inbox(&cfg), &safe_name) {
                Ok(v) => v,
                Err(_) => {
                    send_json(
                        &mut stream,
                        500,
                        "{\"ok\":false,\"error\":\"cannot_create\"}",
                    );
                    return;
                }
            };
            let received = receive_body(&mut reader, &mut out, is_chunked, content_length, max)
                .and_then(|n| out.sync_all().map(|_| n).map_err(|_| "write_failed"));
            drop(out);
            let bytes = received.as_ref().map_or(0, |n| *n);
            if let Err(code) = received {
                // Never leave a truncated file behind or report success for it.
                let _ = fs::remove_file(&dest);
                let http = match code {
                    "too_large" => 413,
                    "length_required" => 411,
                    _ => 400,
                };
                send_json(
                    &mut stream,
                    http,
                    &format!("{{\"ok\":false,\"error\":\"{code}\"}}"),
                );
                return;
            }
            let name = dest.file_name().unwrap_or_default().to_string_lossy();
            let _ = store().record("received", &name, bytes);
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
            set_fx("done:ShareByHand đã nhận");
            send_json(
                &mut stream,
                200,
                &format!(
                    "{{\"ok\":true,\"file\":{}}}",
                    json_escape(&dest.file_name().unwrap_or_default().to_string_lossy())
                ),
            );
        }
        _ => {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        }
    }
}

fn main() {
    let state = Arc::new(Mutex::new(AppState::new()));
    let start_cfg = load_config(&store().config);

    // UDP LAN Discovery responder (supports AirDrop ByHand + legacy Typhon/Isle clients)
    if start_cfg.lan_enabled {
        thread::spawn(|| {
            if let Ok(sock) = UdpSocket::bind(("0.0.0.0", UDP_PORT)) {
                let mut buf = [0u8; 256];
                loop {
                    if let Ok((n, addr)) = sock.recv_from(&mut buf) {
                        if !is_lan_source(addr.ip())
                            || local_ip_for(addr.ip()).parse().is_ok_and(on_public_network)
                        {
                            continue;
                        }
                        let data = &buf[..n];
                        if data.windows(22).any(|w| w == b"AIRDROP_BYHAND_DISCOVE")
                            || data.windows(23).any(|w| w == b"TYPHON_AIRDROP_DISCOVER")
                            || data.windows(22).any(|w| w == b"ISLE_AIRSHARE_DISCOVER")
                        {
                            let cfg = load_config(&store().config);
                            if !cfg.enabled {
                                continue;
                            }
                            // Answer with the address on the requester's network,
                            // not the default-route address.
                            let resp = format!(
                                "{{\"host\":{},\"port\":{HTTP_PORT},\"name\":{},\"service\":\"AirDrop ByHand\"}}",
                                json_escape(&local_ip_for(addr.ip())),
                                json_escape(&cfg.device_name)
                            );
                            let _ = sock.send_to(resp.as_bytes(), addr);
                        }
                    }
                }
            }
        });
    }

    // Settings talks to the daemon here; sharing works without it.
    let share = dbus::Share {
        state: Arc::clone(&state),
        store: store(),
        start: start_share,
    };
    let _dbus = zbus::blocking::connection::Builder::session()
        .and_then(|b| dbus::serve(b, share))
        .map_err(|e| eprintln!("sharebyhand: no D-Bus API: {e}"));

    // ADB reverse loop
    thread::spawn(|| loop {
        if let Some(dev) = get_adb_device() {
            let _ = Command::new("adb")
                .args([
                    "-s",
                    &dev,
                    "reverse",
                    &format!("tcp:{HTTP_PORT}"),
                    &format!("tcp:{HTTP_PORT}"),
                ])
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
            let cfg = load_config(&store().config);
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
            st.shared = None;
            if !spawn_cam_locked(&mut st, "sending", cfg.cam_timeout_secs) {
                st.mode = "idle".into();
            }
        }
    });

    let bind_ip = if start_cfg.lan_enabled {
        "0.0.0.0"
    } else {
        "127.0.0.1"
    };
    let listener = match TcpListener::bind((bind_ip, HTTP_PORT)) {
        Ok(l) => l,
        Err(e) => {
            // Exit non-zero so systemd's Restart=on-failure retries (port busy at login).
            eprintln!("sharebyhand: cannot bind {bind_ip}:{HTTP_PORT}: {e}");
            std::process::exit(1);
        }
    };
    for stream in listener.incoming().flatten() {
        // Bounded concurrency: each connection is a thread; refuse floods.
        if ACTIVE_CONNS.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            ACTIVE_CONNS.fetch_sub(1, Ordering::SeqCst);
            drop(stream);
            continue;
        }
        let st = Arc::clone(&state);
        thread::spawn(move || {
            // Decrement even if the handler panics.
            struct Guard;
            impl Drop for Guard {
                fn drop(&mut self) {
                    ACTIVE_CONNS.fetch_sub(1, Ordering::SeqCst);
                }
            }
            let _g = Guard;
            handle_client(stream, st);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::uuid_for_ip;

    const DEVICES: &str = "GENERAL.CON-UUID:aaaa\nIP4.ADDRESS[1]:10.0.0.5/24\nIP6.ADDRESS[1]:fe80::1/64\n\nGENERAL.CON-UUID:\n\nGENERAL.CON-UUID:bbbb\nIP4.ADDRESS[1]:192.168.1.7/24\n";

    #[test]
    fn finds_the_connection_that_holds_the_local_address() {
        let find = |ip: &str| uuid_for_ip(DEVICES, ip.parse().unwrap());
        assert_eq!(find("10.0.0.5"), Some("aaaa"));
        assert_eq!(find("fe80::1"), Some("aaaa"));
        assert_eq!(find("192.168.1.7"), Some("bbbb"));
        assert_eq!(find("10.0.0.50"), None);
    }
}
