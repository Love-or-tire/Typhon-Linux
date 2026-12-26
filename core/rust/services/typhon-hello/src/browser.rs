// SPDX-License-Identifier: GPL-3.0-or-later
//! The browser extension's way in: WebAuthn requests as JSON, answered like a built-in authenticator.
//!
//! Chrome starts `typhon-hello --browser` (native messaging), which only relays bytes to the running service's
//! socket: one process owns the credentials. Both sides use Chrome's framing (a native-endian u32 length, then JSON).
//! Chrome itself has checked the page's origin against the relying party before the extension hears of a request.

use crate::cbor::{self, Cbor};
use crate::ctap::{sha256_bytes, Authenticator, ERR_CREDENTIAL_EXCLUDED, ERR_UNSUPPORTED_ALGORITHM};
use crate::hmac_secret::hmac;
use crate::log;
use crate::store::Store;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

const MAX_MESSAGE: usize = 1 << 20;
/// SubjectPublicKeyInfo for an uncompressed P-256 point, up to the point itself.
const P256_SPKI: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce,
    0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

type Fail = (&'static str, String);

fn fail(name: &'static str, message: &str) -> Fail {
    (name, message.to_string())
}

fn b64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - chunk.len()));
        (0..=chunk.len()).for_each(|i| out.push(ABC[(n >> (18 - 6 * i)) as usize & 63] as char));
    }
    out
}

fn unb64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6 | u32::from(v)) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

fn text(s: &str) -> Cbor {
    Cbor::Text(s.into())
}

fn bytes_at(v: &Value, pointer: &str) -> Result<Vec<u8>, Fail> {
    v.pointer(pointer)
        .and_then(Value::as_str)
        .and_then(unb64)
        .ok_or_else(|| fail("TypeError", &format!("bad {pointer}")))
}

/// The ids of a credential list; entries of other types are ignored.
fn id_list(list: &Value) -> Vec<Vec<u8>> {
    let list = list.as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter().filter_map(|c| unb64(c["id"].as_str()?)).collect()
}

fn descriptors(ids: Vec<Vec<u8>>) -> Cbor {
    let one = |id| Cbor::Map(vec![(text("id"), Cbor::Bytes(id)), (text("type"), text("public-key"))]);
    Cbor::Array(ids.into_iter().map(one).collect())
}

/// The origin Chrome vouches for: it adds this extension itself, and refuses pages that try to set it.
fn origin(options: &Value) -> Result<(String, bool), Fail> {
    let o = &options["extensions"]["remoteDesktopClientOverride"];
    let origin = o["origin"].as_str().ok_or_else(|| fail("SecurityError", "no origin from the browser"))?;
    Ok((origin.into(), o["sameOriginWithAncestors"].as_bool() == Some(false)))
}

fn host(origin: &str) -> &str {
    let rest = origin.split_once("://").map_or(origin, |(_, r)| r);
    rest.rsplit_once(':').map_or(rest, |(h, port)| if port.bytes().all(|b| b.is_ascii_digit()) { h } else { rest })
}

fn client_data(kind: &str, options: &Value, origin: &str, cross: bool) -> Result<Vec<u8>, Fail> {
    let challenge = b64(&bytes_at(options, "/challenge")?);
    // The order of the members is fixed by the specification.
    Ok(format!(r#"{{"type":"{kind}","challenge":"{challenge}","origin":{},"crossOrigin":{cross}}}"#, json!(origin))
        .into_bytes())
}

pub struct Browser {
    auth: Arc<Authenticator>,
    store: Arc<Store>,
    // One at a time: getAssertion keeps state between calls, and there is one sensor.
    turn: Mutex<()>,
}

impl Browser {
    pub fn new(auth: Arc<Authenticator>, store: Arc<Store>) -> Self {
        Self { auth, store, turn: Mutex::new(()) }
    }

    fn ctap(&self, cmd: u8, body: Vec<(Cbor, Cbor)>, cancel: &AtomicBool) -> Result<Cbor, Fail> {
        let _turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        let request = [&[cmd][..], &cbor::encode(&Cbor::Map(body))].concat();
        let reply = self.auth.handle(&request, cancel, &|| {});
        match reply.first() {
            Some(0) => cbor::decode(&reply[1..]).map_err(|e| fail("UnknownError", e.0)),
            Some(&ERR_CREDENTIAL_EXCLUDED) => Err(fail("InvalidStateError", "This account already has a passkey here.")),
            Some(&ERR_UNSUPPORTED_ALGORITHM) => Err(fail("NotSupportedError", "No supported algorithm was offered.")),
            code => Err(fail("NotAllowedError", &format!("Not verified ({:#04x}).", code.unwrap_or(&0xff)))),
        }
    }

    /// WebAuthn PRF for a passkey whose user has just been verified.
    fn prf(&self, cred_id: &[u8], eval: &Value) -> Option<Value> {
        let secret = self.store.cred_random(cred_id);
        let one = |v: &Value| Some(b64(&hmac(&secret, &[&sha256_bytes(&[b"WebAuthn PRF\0", &unb64(v.as_str()?)?[..]].concat())])));
        let mut out = Map::new();
        out.insert("first".into(), one(&eval["first"])?.into());
        if let Some(second) = one(&eval["second"]) {
            out.insert("second".into(), second.into());
        }
        Some(Value::Object(out))
    }

    fn create(&self, options: &Value, cancel: &AtomicBool) -> Result<Value, Fail> {
        let (origin, cross) = origin(options)?;
        let rp_id = options["rp"]["id"].as_str().unwrap_or(host(&origin));
        let client = client_data("webauthn.create", options, &origin, cross)?;
        let field = |v: &Value| text(v.as_str().unwrap_or(""));
        let user = &options["user"];
        let algs = options["pubKeyCredParams"].as_array().map(Vec::as_slice).unwrap_or_default();
        let algs = algs.iter().filter_map(|p| {
            Some(Cbor::Map(vec![(text("alg"), Cbor::Int(p["alg"].as_i64()?)), (text("type"), field(&p["type"]))]))
        });
        let mut body = vec![
            (Cbor::Int(1), Cbor::Bytes(sha256_bytes(&client).to_vec())),
            (Cbor::Int(2), Cbor::Map(vec![(text("id"), text(rp_id)), (text("name"), field(&options["rp"]["name"]))])),
            (
                Cbor::Int(3),
                Cbor::Map(vec![
                    (text("id"), Cbor::Bytes(bytes_at(options, "/user/id")?)),
                    (text("name"), field(&user["name"])),
                    (text("displayName"), field(&user["displayName"])),
                ]),
            ),
            (Cbor::Int(4), Cbor::Array(algs.collect())),
        ];
        let excluded = id_list(&options["excludeCredentials"]);
        if !excluded.is_empty() {
            body.push((Cbor::Int(5), descriptors(excluded)));
        }
        // Always discoverable, like every built-in authenticator: that is what lets the sign-in box suggest it.
        body.push((Cbor::Int(7), Cbor::Map(vec![(text("rk"), Cbor::Bool(true)), (text("uv"), Cbor::Bool(true))])));
        let made = self.ctap(0x01, body, cancel)?;

        let broken = || fail("UnknownError", "bad authenticator data");
        let auth_data = made.get_int(2).and_then(Cbor::as_bytes).ok_or_else(broken)?;
        let len = usize::from(u16::from_be_bytes([*auth_data.get(53).ok_or_else(broken)?, *auth_data.get(54).ok_or_else(broken)?]));
        let id = auth_data.get(55..55 + len).ok_or_else(broken)?;
        let cose = cbor::decode(&auth_data[55 + len..]).map_err(|_| broken())?;
        let coord = |k| cose.get_int(k).and_then(Cbor::as_bytes).ok_or_else(broken);
        let spki = [&P256_SPKI[..], &[4], coord(-2)?, coord(-3)?].concat();
        let attestation = cbor::encode(&Cbor::Map(vec![
            (text("fmt"), text("none")),
            (text("attStmt"), Cbor::Map(vec![])),
            (text("authData"), Cbor::Bytes(auth_data.to_vec())),
        ]));

        let asked = &options["extensions"];
        let mut extensions = Map::new();
        if asked["credProps"] == true {
            extensions.insert("credProps".into(), json!({"rk": true}));
        }
        if asked["prf"].is_object() {
            let mut prf = json!({"enabled": true});
            if let Some(results) = self.prf(id, &asked["prf"]["eval"]) {
                prf["results"] = results;
            }
            extensions.insert("prf".into(), prf);
        }
        Ok(json!({
            "id": b64(id), "rawId": b64(id), "type": "public-key", "authenticatorAttachment": "platform",
            "clientExtensionResults": extensions,
            "response": {
                "clientDataJSON": b64(&client), "attestationObject": b64(&attestation),
                "authenticatorData": b64(auth_data), "transports": ["internal"],
                "publicKey": b64(&spki), "publicKeyAlgorithm": -7,
            },
        }))
    }

    fn get(&self, options: &Value, account: Option<&str>, cancel: &AtomicBool) -> Result<Value, Fail> {
        let (origin, cross) = origin(options)?;
        let rp_id = options["rpId"].as_str().unwrap_or(host(&origin));
        let client = client_data("webauthn.get", options, &origin, cross)?;
        let mut allowed = id_list(&options["allowCredentials"]);
        if let Some(account) = account {
            let id = unb64(account).ok_or_else(|| fail("TypeError", "bad account"))?;
            if !allowed.is_empty() && !allowed.contains(&id) {
                return Err(fail("NotAllowedError", "The site did not ask for this passkey."));
            }
            allowed = vec![id];
        }
        let mut body = vec![
            (Cbor::Int(1), text(rp_id)),
            (Cbor::Int(2), Cbor::Bytes(sha256_bytes(&client).to_vec())),
        ];
        if !allowed.is_empty() {
            body.push((Cbor::Int(3), descriptors(allowed)));
        }
        let got = self.ctap(0x02, body, cancel)?;

        let broken = || fail("UnknownError", "bad assertion");
        let part = |k| got.get_int(k).and_then(Cbor::as_bytes).ok_or_else(broken);
        let id = got.get_int(1).and_then(|c| c.get_str("id")).and_then(Cbor::as_bytes).ok_or_else(broken)?;
        let hex_id = hex::encode(id);
        let known = self.store.for_rp(rp_id).into_iter().find(|c| c.id == hex_id);
        let user = known.and_then(|c| hex::decode(c.user).ok()).map(|u| b64(&u));

        let mut extensions = Map::new();
        let prf = &options["extensions"]["prf"];
        if prf.is_object() {
            let eval = prf["evalByCredential"].get(b64(id)).unwrap_or(&prf["eval"]);
            extensions.insert("prf".into(), self.prf(id, eval).map_or(json!({}), |r| json!({"results": r})));
        }
        let mut response = json!({
            "clientDataJSON": b64(&client), "authenticatorData": b64(part(2)?), "signature": b64(part(3)?),
        });
        if let Some(user) = user {
            response["userHandle"] = user.into();
        }
        Ok(json!({
            "id": b64(id), "rawId": b64(id), "type": "public-key", "authenticatorAttachment": "platform",
            "clientExtensionResults": extensions, "response": response,
        }))
    }

    /// The passkeys kept here for a site, newest first; with an allow list, only those on it.
    fn accounts(&self, rp_id: &str, allow: &Value) -> Value {
        let named = self.store.for_rp(rp_id);
        let show = |id: &[u8], name: &str, display: &str| json!({"id": b64(id), "name": name, "display": display});
        let allowed = id_list(allow);
        if allowed.is_empty() {
            let all = named.iter().filter_map(|c| Some(show(&hex::decode(&c.id).ok()?, &c.name, &c.display)));
            return all.collect();
        }
        let rp_hash = sha256_bytes(rp_id.as_bytes());
        let ours = allowed.iter().filter(|id| self.store.unwrap(id, &rp_hash).is_some());
        ours.map(|id| {
            let hex_id = hex::encode(id);
            let known = named.iter().find(|c| c.id == hex_id);
            show(id, known.map_or("", |c| &c.name), known.map_or("", |c| &c.display))
        })
        .collect()
    }

    fn answer(&self, request: &Value, cancel: &AtomicBool) -> Value {
        let options = &request["options"];
        let result = match request["op"].as_str() {
            Some("accounts") => Ok(self.accounts(request["rpId"].as_str().unwrap_or(""), &request["allow"])),
            Some("create") => self.create(options, cancel),
            Some("get") => self.get(options, request["account"].as_str(), cancel),
            _ => Err(fail("NotSupportedError", "unknown request")),
        };
        match result {
            Ok(value) => json!({"id": request["id"], "ok": value}),
            Err((name, message)) => json!({"id": request["id"], "error": {"name": name, "message": message}}),
        }
    }

    fn serve(self: Arc<Self>, mut stream: UnixStream) {
        let Ok(out) = stream.try_clone() else { return };
        let out = Arc::new(Mutex::new(out));
        let running: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>> = Arc::default();
        while let Ok(Some(request)) = read_message(&mut stream) {
            let id = request["id"].to_string();
            if request["op"] == "cancel" {
                if let Some(flag) = running.lock().unwrap_or_else(|e| e.into_inner()).get(&id) {
                    flag.store(true, Ordering::Relaxed);
                }
                continue;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            running.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), Arc::clone(&cancel));
            let (me, out, running) = (Arc::clone(&self), Arc::clone(&out), Arc::clone(&running));
            thread::spawn(move || {
                let reply = me.answer(&request, &cancel);
                running.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
                let _ = write_message(&mut *out.lock().unwrap_or_else(|e| e.into_inner()), &reply);
            });
        }
        // The browser has gone: let go of the sensor.
        running.lock().unwrap_or_else(|e| e.into_inner()).values().for_each(|c| c.store(true, Ordering::Relaxed));
    }
}

fn read_message(from: &mut impl Read) -> io::Result<Option<Value>> {
    let mut len = [0u8; 4];
    match from.read_exact(&mut len) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        other => other?,
    }
    let len = u32::from_ne_bytes(len) as usize;
    if len > MAX_MESSAGE {
        return Err(io::Error::other("message too long"));
    }
    let mut body = vec![0u8; len];
    from.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

fn write_message(to: &mut impl Write, value: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(value)?;
    to.write_all(&[&(body.len() as u32).to_ne_bytes()[..], &body].concat())?;
    to.flush()
}

fn socket_path() -> PathBuf {
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    // SAFETY: getuid cannot fail.
    let run = run.unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })));
    run.join("typhon-hello/browser.sock")
}

/// Whether another service answers on the socket. A second one would take it away and leave Chrome with neither.
pub fn is_served() -> bool {
    UnixStream::connect(socket_path()).is_ok()
}

/// Serves the extension in the background. Without it the virtual security key still works.
pub fn listen(browser: Arc<Browser>) -> io::Result<()> {
    let path = socket_path();
    if let Some(dir) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = UnixListener::bind(&path)?;
    thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let browser = Arc::clone(&browser);
                    thread::spawn(move || browser.serve(stream));
                }
                Err(e) => {
                    log(&format!("browser socket: {e}"));
                    thread::sleep(std::time::Duration::from_secs(1));
                }
            }
        }
    });
    Ok(())
}

/// `typhon-hello --browser`: what Chrome starts. Bytes in, bytes out.
pub fn relay() -> io::Result<()> {
    let stream = UnixStream::connect(socket_path())?;
    let (mut to, mut from) = (stream.try_clone()?, stream);
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut to);
        let _ = to.shutdown(Shutdown::Both);
    });
    // Not io::copy: stdout is line buffered, and a reply has no newline.
    let mut out = io::stdout().lock();
    let mut buf = [0u8; 8192];
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        out.write_all(&buf[..n])?;
        out.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
    use p256::pkcs8::DecodePublicKey;

    fn browser(tag: &str, approve: bool) -> (Arc<Browser>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("typhon-hello-browser-{tag}-{}", std::process::id()));
        let store = Arc::new(Store::open(&dir).unwrap());
        let auth = Arc::new(Authenticator::new(
            Arc::clone(&store),
            Arc::new(move |cancel, _| {
                while !approve && !cancel.load(Ordering::Relaxed) {
                    thread::sleep(std::time::Duration::from_millis(5));
                }
                approve
            }),
        ));
        (Arc::new(Browser::new(auth, store)), dir)
    }

    fn options(more: Value) -> Value {
        let mut o = json!({
            "challenge": b64(b"challenge"), "rpId": "example.com", "rp": {"id": "example.com", "name": "E"},
            "user": {"id": b64(b"u1"), "name": "phuc", "displayName": "Phuc"},
            "pubKeyCredParams": [{"type": "public-key", "alg": -7}],
            "extensions": {"credProps": true, "prf": {"eval": {"first": b64(b"salt")}},
                "remoteDesktopClientOverride": {"origin": "https://login.example.com", "sameOriginWithAncestors": true}},
        });
        more.as_object().unwrap().iter().for_each(|(k, v)| o[k] = v.clone());
        o
    }

    #[test]
    fn base64url_round_trip() {
        for (plain, coded) in [(&b""[..], ""), (b"f", "Zg"), (b"fo", "Zm8"), (b"foo", "Zm9v"), (b"\xff\xfe\xfd\xfc", "__79_A")] {
            assert_eq!(b64(plain), coded);
            assert_eq!(unb64(coded).unwrap(), plain);
        }
        assert_eq!(unb64("a b"), None);
    }

    #[test]
    fn make_list_and_sign() {
        let (b, dir) = browser("flow", true);
        let go = AtomicBool::new(false);
        let made = b.create(&options(json!({})), &go).unwrap();
        assert_eq!(made["clientExtensionResults"]["credProps"]["rk"], true);
        let id = made["id"].as_str().unwrap();
        let der = unb64(made["response"]["publicKey"].as_str().unwrap()).unwrap();
        let key = VerifyingKey::from_public_key_der(&der).unwrap();

        assert_eq!(b.accounts("example.com", &Value::Null), json!([{"id": id, "name": "phuc", "display": "Phuc"}]));
        assert_eq!(b.accounts("example.com", &json!([{"id": "AAAA"}])), json!([]));
        assert_eq!(b.accounts("evil.com", &json!([{"id": id}])), json!([]));

        let got = b.get(&options(json!({})), Some(id), &go).unwrap();
        let part = |k: &str| unb64(got["response"][k].as_str().unwrap()).unwrap();
        assert_eq!(part("userHandle"), b"u1");
        let client = part("clientDataJSON");
        let parsed: Value = serde_json::from_slice(&client).unwrap();
        assert_eq!(parsed["origin"], "https://login.example.com");
        assert_eq!(parsed["type"], "webauthn.get");
        let signed = [part("authenticatorData"), sha256_bytes(&client).to_vec()].concat();
        key.verify(&signed, &Signature::from_der(&part("signature")).unwrap()).unwrap();
        // The same secret at creation and at every sign-in.
        assert_eq!(got["clientExtensionResults"]["prf"]["results"], made["clientExtensionResults"]["prf"]["results"]);
        assert!(got["clientExtensionResults"]["prf"]["results"]["first"].is_string());

        let again = b.create(&options(json!({"excludeCredentials": [{"id": id, "type": "public-key"}]})), &go);
        assert_eq!(again.unwrap_err().0, "InvalidStateError");
        assert_eq!(b.get(&options(json!({"allowCredentials": [{"id": "AAAA"}]})), Some(id), &go).unwrap_err().0, "NotAllowedError");
        assert_eq!(b.get(&options(json!({"extensions": {}})), None, &go).unwrap_err().0, "SecurityError");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cancel_and_hang_up_release_the_sensor() {
        let (b, dir) = browser("cancel", false);
        let (mut near, far) = UnixStream::pair().unwrap();
        let server = Arc::clone(&b);
        let served = thread::spawn(move || server.serve(far));
        write_message(&mut near, &json!({"id": 1, "op": "create", "options": options(json!({}))})).unwrap();
        // Answered while the first request still waits for the finger.
        write_message(&mut near, &json!({"id": 2, "op": "accounts", "rpId": "example.com"})).unwrap();
        assert_eq!(read_message(&mut near).unwrap().unwrap(), json!({"id": 2, "ok": []}));
        write_message(&mut near, &json!({"id": 1, "op": "cancel"})).unwrap();
        assert_eq!(read_message(&mut near).unwrap().unwrap()["error"]["name"], "NotAllowedError");
        write_message(&mut near, &json!({"id": 3, "op": "create", "options": options(json!({}))})).unwrap();
        drop(near);
        served.join().unwrap();
        drop(b.turn.lock());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://a.example.com"), "a.example.com");
        assert_eq!(host("http://localhost:8080"), "localhost");
    }
}
