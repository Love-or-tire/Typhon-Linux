//! Sending to another Typhon PC. It runs the same daemon as the one the phone talks to, so this
//! is the phone's side of that protocol: UDP discovery, `/api/pair`, `/api/upload`,
//! `/api/open-url`. Plain HTTP on the local network, as the protocol is.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const DISCOVERY_PORT: u16 = 5891;
const DISCOVER: &[u8] = b"AIRDROP_BYHAND_DISCOVER";
/// The other person has 30 s to answer the pairing dialog.
const PAIR_WAIT: Duration = Duration::from_secs(40);

#[derive(Clone, Debug, PartialEq)]
pub struct Peer {
    pub name: String,
    pub address: SocketAddr,
}

/// A discovery reply, if it is one.
fn parse_reply(data: &[u8]) -> Option<Peer> {
    let json: serde_json::Value = serde_json::from_slice(data).ok()?;
    let host: IpAddr = json["host"].as_str()?.parse().ok()?;
    let port = u16::try_from(json["port"].as_u64()?).ok()?;
    let name: String = json["name"]
        .as_str()?
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    Some(Peer {
        name,
        address: SocketAddr::new(host, port),
    })
}

/// Only this machine can bind its own addresses.
fn is_own(ip: IpAddr) -> bool {
    ip.is_loopback() || UdpSocket::bind((ip, 0)).is_ok()
}

/// Other PCs answering within `wait`.
pub fn discover(wait: Duration) -> io::Result<Vec<Peer>> {
    let socket = UdpSocket::bind(("0.0.0.0", 0))?;
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(Duration::from_millis(200)))?;
    // No route for broadcast (no network) just means there is nobody to find.
    if socket
        .send_to(DISCOVER, ("255.255.255.255", DISCOVERY_PORT))
        .is_err()
    {
        return Ok(Vec::new());
    }
    let end = Instant::now() + wait;
    let mut found: Vec<Peer> = Vec::new();
    let mut buf = [0u8; 1024];
    while Instant::now() < end {
        let Ok((n, _)) = socket.recv_from(&mut buf) else {
            continue;
        };
        if let Some(peer) = parse_reply(&buf[..n]) {
            if !is_own(peer.address.ip()) && !found.contains(&peer) {
                found.push(peer);
            }
        }
    }
    Ok(found)
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// One POST with an optional file as body; returns the status and the JSON answer.
fn post(to: SocketAddr, target: &str, body: Option<&Path>) -> io::Result<(u16, serde_json::Value)> {
    let mut stream = TcpStream::connect_timeout(&to, Duration::from_secs(5))?;
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    stream.set_write_timeout(Some(Duration::from_secs(60)))?;
    let file = body.map(File::open).transpose()?;
    let length = match &file {
        Some(f) => f.metadata()?.len(),
        None => 0,
    };
    write!(
        stream,
        "POST {target} HTTP/1.1\r\nHost: {to}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    )?;
    if let Some(mut file) = file {
        io::copy(&mut file, &mut stream)?;
    }
    let mut reader = BufReader::new(stream.take(1 << 16));
    let mut status = String::new();
    reader.read_line(&mut status)?;
    let code = status
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| io::Error::other("the other machine did not answer in HTTP"))?;
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        line.clear();
    }
    let mut body = Vec::new();
    reader.read_to_end(&mut body)?;
    Ok((code, serde_json::from_slice(&body).unwrap_or_default()))
}

/// Keys of the PCs this user paired with: `address <tab> key`.
pub struct Keys(pub PathBuf);

impl Keys {
    pub fn at_home() -> io::Result<Self> {
        let home = std::env::var_os("HOME").ok_or_else(|| io::Error::other("no HOME"))?;
        Ok(Self(
            Path::new(&home).join(".config/typhon/sharebyhand-peers.tsv"),
        ))
    }

    fn all(&self) -> BTreeMap<String, String> {
        fs::read_to_string(&self.0)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(a, k)| (a.to_owned(), k.to_owned()))
            .collect()
    }

    pub fn get(&self, host: IpAddr) -> Option<String> {
        self.all().remove(&host.to_string())
    }

    pub fn set(&self, host: IpAddr, key: Option<&str>) -> io::Result<()> {
        let mut all = self.all();
        match key {
            Some(key) => all.insert(host.to_string(), key.to_owned()),
            None => all.remove(&host.to_string()),
        };
        if let Some(dir) = self.0.parent() {
            fs::create_dir_all(dir)?;
        }
        let text: String = all.iter().map(|(a, k)| format!("{a}\t{k}\n")).collect();
        fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&self.0)?
            .write_all(text.as_bytes())
    }
}

/// Asks the other machine for a key; its user has to allow it on screen.
fn pair(peer: &Peer, code: &str) -> io::Result<String> {
    let end = Instant::now() + PAIR_WAIT;
    loop {
        let (status, answer) = post(
            peer.address,
            &format!("/api/pair?key={}", encode(code)),
            None,
        )?;
        if let Some(key) = answer["pair_key"].as_str() {
            return Ok(key.to_owned());
        }
        let error = answer["error"].as_str().unwrap_or("");
        if !matches!(error, "pending_confirmation" | "busy") || Instant::now() > end {
            return Err(io::Error::other(format!(
                "{} did not allow pairing ({status} {error})",
                peer.name
            )));
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
}

/// What one send carries.
pub enum Parcel<'a> {
    Link(&'a str),
    Files(&'a [PathBuf]),
}

fn deliver(to: SocketAddr, key: &str, parcel: &Parcel<'_>) -> io::Result<bool> {
    let key = encode(key);
    let requests: Vec<(String, Option<&Path>)> = match parcel {
        Parcel::Link(url) => vec![(format!("/api/open-url?key={key}&url={}", encode(url)), None)],
        Parcel::Files(files) => files
            .iter()
            .map(|f| {
                let name = f.file_name().unwrap_or_default().to_string_lossy();
                (
                    format!("/api/upload?key={key}&name={}", encode(&name)),
                    Some(f.as_path()),
                )
            })
            .collect(),
    };
    for (target, body) in requests {
        let (status, answer) = post(to, &target, body)?;
        if status == 403 {
            return Ok(false);
        }
        if status != 200 || answer["ok"] != true {
            return Err(io::Error::other(format!("refused: {status} {answer}")));
        }
    }
    Ok(true)
}

/// Sends, pairing first if this user has no key the other machine still accepts.
pub fn send(peer: &Peer, keys: &Keys, code: &str, parcel: &Parcel<'_>) -> io::Result<()> {
    let ip = peer.address.ip();
    if let Some(key) = keys.get(ip) {
        if deliver(peer.address, &key, parcel)? {
            return Ok(());
        }
        keys.set(ip, None)?;
    }
    let key = pair(peer, code)?;
    keys.set(ip, Some(&key))?;
    if deliver(peer.address, &key, parcel)? {
        Ok(())
    } else {
        Err(io::Error::other("the new key was refused"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Answers one request per scripted reply and records the request lines and bodies.
    fn fake(replies: Vec<(u16, &'static str)>) -> (Peer, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for (code, body) in replies {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let (mut first, mut line, mut length) = (String::new(), String::new(), 0usize);
                reader.read_line(&mut first).unwrap();
                while reader.read_line(&mut line).unwrap() > 2 {
                    if let Some(v) = line.strip_prefix("Content-Length: ") {
                        length = v.trim().parse().unwrap();
                    }
                    line.clear();
                }
                let mut sent = vec![0; length];
                reader.read_exact(&mut sent).unwrap();
                log.lock().unwrap().push(format!(
                    "{} {}",
                    first.split(' ').nth(1).unwrap(),
                    String::from_utf8_lossy(&sent)
                ));
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {code} X\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        (
            Peer {
                name: "other".into(),
                address,
            },
            seen,
        )
    }

    #[test]
    fn pairs_once_then_sends_and_pairs_again_when_forgotten() {
        let dir = std::env::temp_dir().join(format!("typhon-peers-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("báo cáo.txt");
        fs::write(&file, "nội dung").unwrap();
        let keys = Keys(dir.join("keys.tsv"));
        let _ = fs::remove_file(&keys.0);

        let (peer, seen) = fake(vec![
            (403, r#"{"ok":false,"error":"pending_confirmation"}"#),
            (200, r#"{"ok":true,"pair_key":"K1"}"#),
            (200, r#"{"ok":true}"#),
            // later: the key was forgotten on the other side
            (403, r#"{"ok":false,"error":"unpaired"}"#),
            (200, r#"{"ok":true,"pair_key":"K2"}"#),
            (200, r#"{"ok":true}"#),
        ]);
        let files = [file];
        send(&peer, &keys, "pc-1", &Parcel::Files(&files)).unwrap();
        assert_eq!(keys.get(peer.address.ip()), Some("K1".into()));
        send(
            &peer,
            &keys,
            "pc-1",
            &Parcel::Link("https://e.org/?a=1&b=2"),
        )
        .unwrap();
        assert_eq!(keys.get(peer.address.ip()), Some("K2".into()));

        let seen = seen.lock().unwrap();
        assert_eq!(seen[0], "/api/pair?key=pc-1 ");
        assert_eq!(
            seen[2],
            "/api/upload?key=K1&name=b%C3%A1o%20c%C3%A1o.txt nội dung"
        );
        assert_eq!(
            seen[5],
            "/api/open-url?key=K2&url=https%3A%2F%2Fe.org%2F%3Fa%3D1%26b%3D2 "
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_discovery_replies() {
        let peer = parse_reply(br#"{"host":"192.168.1.7","port":5890,"name":"pc","service":"x"}"#)
            .unwrap();
        assert_eq!(peer.address.to_string(), "192.168.1.7:5890");
        assert!(parse_reply(b"AIRDROP_BYHAND_DISCOVER").is_none());
    }
}
