//! `typhon share`: the client of the ShareByHand menu entries. The phone is served by the daemon
//! (D-Bus); another PC is sent to directly.

use crate::peers::{self, Keys, Parcel, Peer};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use typhon_common::{Result, TyphonError};
use typhon_dbus::ShareProxy;
use zbus::zvariant::Value;

const SEARCH: Duration = Duration::from_millis(1200);
const PHONE: &str = "Điện thoại";

fn is_link(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    (low.starts_with("http://") || low.starts_with("https://"))
        && !text.contains(char::is_whitespace)
}

/// The address in a `.url` (Windows) or `.desktop` link file.
fn link_in(file: &str, content: &str) -> Option<String> {
    let extension = Path::new(file).extension()?.to_str()?.to_ascii_lowercase();
    if extension != "url" && extension != "desktop" {
        return None;
    }
    content
        .lines()
        .find_map(|l| l.trim().strip_prefix("URL="))
        .map(str::trim)
        .filter(|u| is_link(u))
        .map(str::to_owned)
}

fn decode_uri(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .filter(|_| bytes[i] == b'%')
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Links stay as they are, a link file becomes its link, and everything else an absolute path,
/// since the daemon has its own working directory.
fn resolve(item: String, cwd: &Path) -> String {
    if is_link(&item) {
        return item;
    }
    let path = match item.strip_prefix("file://") {
        Some(rest) => PathBuf::from(decode_uri(rest)),
        None => cwd.join(&item),
    };
    let text = path.to_string_lossy().into_owned();
    fs::File::open(&path)
        .ok()
        .and_then(|f| {
            let mut head = String::new();
            f.take(64 * 1024).read_to_string(&mut head).ok()?;
            link_in(&text, &head)
        })
        .unwrap_or(text)
}

/// Text that is only a link is sent as a link.
fn as_items(text: String) -> std::result::Result<Vec<String>, String> {
    let trimmed = text.trim();
    if is_link(trimmed) {
        Ok(vec![trimmed.to_owned()])
    } else {
        Err(text)
    }
}

fn outcome(answer: &str, paired: bool) -> String {
    let mut text = match answer {
        "camera" => "Camera đang chờ: xòe tay rồi nắm lại để gửi.",
        _ => "Đã sẵn sàng, mở ShareByHand trên điện thoại để nhận.",
    }
    .to_owned();
    if !paired {
        text.push_str(" Chưa có điện thoại nào được ghép đôi.");
    }
    text
}

async fn to_phone(what: std::result::Result<Vec<String>, String>) -> zbus::Result<String> {
    let bus = zbus::Connection::session().await?;
    let share = ShareProxy::new(&bus).await?;
    let answer = match what {
        Ok(items) => share.share(&items).await?,
        Err(text) => share.share_text(&text).await?,
    };
    let paired = !share.list_devices().await?.is_empty();
    Ok(outcome(&answer, paired))
}

/// This machine's code, shown in the other one's pairing dialog.
fn my_code() -> String {
    let host = fs::read_to_string("/etc/hostname").unwrap_or_default();
    let host: String = host
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(32)
        .collect();
    format!("pc-{host}")
}

fn to_pc(peer: &Peer, what: std::result::Result<Vec<String>, String>) -> io::Result<String> {
    let keys = Keys::at_home()?;
    let mut temporary = None;
    let items = match what {
        Ok(items) => items,
        Err(text) => {
            let dir = std::env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .ok_or_else(|| io::Error::other("no XDG_RUNTIME_DIR"))?;
            let file = dir.join("sharebyhand-text.txt");
            fs::write(&file, text)?;
            temporary = Some(file.clone());
            vec![file.to_string_lossy().into_owned()]
        }
    };
    let files: Vec<PathBuf>;
    let parcel = match &items[..] {
        [one] if is_link(one) => Parcel::Link(one),
        _ => {
            files = items.iter().map(PathBuf::from).collect();
            if let Some(bad) = files.iter().find(|f| !f.is_file()) {
                return Err(io::Error::other(format!("not a file: {}", bad.display())));
            }
            Parcel::Files(&files)
        }
    };
    let result = peers::send(peer, &keys, &my_code(), &parcel);
    if let Some(file) = temporary {
        let _ = fs::remove_file(file);
    }
    result.map(|()| format!("Đã gửi sang {}.", peer.name))
}

/// Asks where to send. With no other PC around there is nothing to ask. `None`: cancelled.
fn pick(found: &[Peer]) -> io::Result<Option<Option<Peer>>> {
    if found.is_empty() {
        return Ok(Some(None));
    }
    let mut zenity = Command::new("zenity");
    zenity.args([
        "--list",
        "--title=ShareByHand",
        "--text=Gửi tới đâu?",
        "--column=Số",
        "--column=Nơi nhận",
        "--print-column=1",
        "--hide-column=1",
        "0",
        PHONE,
    ]);
    for (i, peer) in found.iter().enumerate() {
        zenity.arg((i + 1).to_string());
        zenity.arg(format!("{} ({})", peer.name, peer.address.ip()));
    }
    let out = zenity.output()?;
    let choice = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<usize>()
        .ok();
    Ok(match choice {
        Some(0) => Some(None),
        Some(n) => found.get(n - 1).cloned().map(Some),
        None => None,
    })
}

async fn show(message: &str) -> zbus::Result<()> {
    let bus = zbus::Connection::session().await?;
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    bus.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(
            "ShareByHand",
            0u32,
            "typhon-logo",
            "ShareByHand",
            message,
            Vec::<&str>::new(),
            hints,
            -1i32,
        ),
    )
    .await
    .map(drop)
}

/// Where the user wants it to go.
pub enum Target {
    Phone,
    Ask,
    Pc(String),
}

async fn send(
    what: std::result::Result<Vec<String>, String>,
    target: Target,
) -> std::result::Result<Option<String>, String> {
    let peer = match target {
        Target::Phone => None,
        Target::Ask => {
            let found = peers::discover(SEARCH).map_err(|e| e.to_string())?;
            match pick(&found).map_err(|e| e.to_string())? {
                Some(choice) => choice,
                None => return Ok(None),
            }
        }
        Target::Pc(wanted) => Some(
            peers::discover(SEARCH)
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|p| p.name == wanted || p.address.ip().to_string() == wanted)
                .ok_or_else(|| format!("không thấy máy {wanted} trong mạng"))?,
        ),
    };
    match peer {
        Some(peer) => to_pc(&peer, what).map_err(|e| e.to_string()),
        None => to_phone(what).await.map_err(|e| e.to_string()),
    }
    .map(Some)
}

pub async fn run(
    items: Vec<String>,
    text: Option<String>,
    target: Target,
    notify: bool,
) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let what = match text {
        Some(text) => as_items(text),
        None => Ok(items.into_iter().map(|i| resolve(i, &cwd)).collect()),
    };
    let result = send(what, target).await;
    let message = match &result {
        Ok(Some(message)) => message.clone(),
        Ok(None) => return Ok(()),
        Err(e) => format!("Không chia sẻ được: {e}"),
    };
    if notify {
        // The share already happened or failed; a missing notification server changes nothing.
        let _ = show(&message).await;
    }
    match result {
        Ok(_) => {
            // Not println!: the Chrome host's standard output carries its protocol.
            let _ = writeln!(io::stderr(), "{message}");
            Ok(())
        }
        Err(e) => Err(TyphonError::package(e)),
    }
}

/// Lists the other PCs that can be sent to.
pub fn list_peers() -> Result<()> {
    let found = peers::discover(SEARCH)?;
    for peer in &found {
        println!("{}\t{}", peer.name, peer.address.ip());
    }
    if found.is_empty() {
        eprintln!("Không thấy máy Typhon nào khác trong mạng.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_files_and_link_text_become_links() {
        let cwd = Path::new("/home/a");
        assert_eq!(resolve("b c.txt".into(), cwd), "/home/a/b c.txt");
        assert_eq!(resolve("file:///x/a%20b".into(), cwd), "/x/a b");
        assert_eq!(resolve("https://e.org/".into(), cwd), "https://e.org/");
        let url = "https://www.youtube.com/watch?v=x";
        let content = format!("[InternetShortcut]\r\nURL={url}\r\n");
        assert_eq!(link_in("/a/video.url", &content), Some(url.into()));
        assert_eq!(link_in("/a/video.txt", &content), None);
        assert_eq!(link_in("/a/x.desktop", "URL=file:///etc/passwd"), None);
        assert_eq!(as_items(format!(" {url}\n")), Ok(vec![url.into()]));
        assert!(as_items("xem cái này".into()).is_err());
        assert!(outcome("camera", false).contains("Chưa có điện thoại"));
    }
}
