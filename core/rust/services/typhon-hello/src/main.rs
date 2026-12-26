// SPDX-License-Identifier: GPL-3.0-or-later
//! Typhon Hello: passkeys in Chrome (and any WebAuthn browser) unlocked with the laptop's fingerprint.
//!
//!     typhon-hello              run the authenticator (a user service)
//!     typhon-hello --browser   relay Chrome's native messaging to the running service (Chrome starts it)
//!     typhon-hello --selftest   exercise CTAP2 end to end without a sensor or a device (no root needed)

mod browser;
mod cbor;
mod ctap;
mod fprint;
mod hid;
mod hmac_secret;
mod seal;
mod store;
mod uhid;

use cbor::Cbor;
use ctap::{
    sha256_bytes, Authenticator, ERR_CREDENTIAL_EXCLUDED, ERR_KEEPALIVE_CANCEL, ERR_NOT_ALLOWED,
    ERR_NO_CREDENTIALS, ERR_PIN_NOT_SET, ERR_UNSUPPORTED_ALGORITHM,
};
use hid::{Hid, BROADCAST, CMD_CBOR, CMD_INIT};
use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use p256::EncodedPoint;
use rand_core::{OsRng, RngCore};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use store::Store;

pub fn log(msg: &str) {
    eprintln!("typhon-hello: {msg}");
}

fn data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("TYPHON_HELLO_DIR") {
        if !custom.is_empty() {
            return PathBuf::from(custom);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("typhon-hello");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".local/share/typhon-hello")
}

pub fn selftest() -> Result<(), String> {
    let mut rnd = [0u8; 8];
    OsRng.fill_bytes(&mut rnd);
    let tmp_dir = std::env::temp_dir().join(format!(
        "typhon-hello-selftest-{}-{}",
        std::process::id(),
        hex::encode(rnd)
    ));

    let res = selftest_in_dir(&tmp_dir);
    let _ = std::fs::remove_dir_all(&tmp_dir);
    res?;
    println!("selftest ok");
    Ok(())
}

fn selftest_in_dir(tmp: &std::path::Path) -> Result<(), String> {
    let island_test_path = tmp.join("isle-web-auth-event");
    let island_cl = island_test_path.clone();
    let fake_verify: Arc<ctap::VerifyFn> = Arc::new(move |cancel, _ka| {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        fprint::emit_island_touchid_to(&island_cl);
        true
    });

    let store = Arc::new(Store::open(tmp)?);
    let auth = Arc::new(Authenticator::new(
        Arc::clone(&store),
        Arc::clone(&fake_verify),
    ));
    let cancel = AtomicBool::new(false);
    let ka = || {};

    let call = |auth_ref: &Authenticator, cmd: u8, body: Option<Cbor>| -> Result<Option<Cbor>, String> {
        let mut req = vec![cmd];
        if let Some(b) = body {
            req.extend_from_slice(&cbor::encode(&b));
        }
        let r = auth_ref.handle(&req, &cancel, &ka);
        if r.is_empty() || r[0] != 0 {
            return Err(format!(
                "command 0x{cmd:02x} returned status 0x{:02x}",
                r.first().copied().unwrap_or(0xff)
            ));
        }
        if r.len() > 1 {
            cbor::decode(&r[1..])
                .map(Some)
                .map_err(|e| format!("decode reply 0x{cmd:02x}: {}", e.0))
        } else {
            Ok(None)
        }
    };

    // 1. getInfo (0x04)
    let info = call(&auth, 0x04, None)?.ok_or("empty getInfo")?;
    let opts = info.get_int(4).ok_or("missing options")?;
    if opts.get_str("uv").and_then(|v| v.as_bool()) != Some(true)
        || opts.get_str("rk").and_then(|v| v.as_bool()) != Some(true)
    {
        return Err("uv/rk options mismatch".into());
    }
    let versions = info
        .get_int(1)
        .and_then(|v| v.as_array())
        .ok_or("missing versions")?;
    if !versions.iter().any(|v| v.as_str() == Some("FIDO_2_0")) {
        return Err("FIDO_2_0 missing".into());
    }

    // 2. makeCredential (0x01) with rk=true, uv=true
    let cdh = sha256_bytes(b"client data");
    let make_req = Cbor::Map(vec![
        (Cbor::Int(1), Cbor::Bytes(cdh.to_vec())),
        (
            Cbor::Int(2),
            Cbor::Map(vec![
                (Cbor::Text("id".into()), Cbor::Text("example.com".into())),
                (Cbor::Text("name".into()), Cbor::Text("Example".into())),
            ]),
        ),
        (
            Cbor::Int(3),
            Cbor::Map(vec![
                (Cbor::Text("id".into()), Cbor::Bytes(b"user-1".to_vec())),
                (Cbor::Text("name".into()), Cbor::Text("phuc".into())),
                (Cbor::Text("displayName".into()), Cbor::Text("Phuc".into())),
            ]),
        ),
        (
            Cbor::Int(4),
            Cbor::Array(vec![Cbor::Map(vec![
                (Cbor::Text("alg".into()), Cbor::Int(-7)),
                (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
            ])]),
        ),
        (
            Cbor::Int(7),
            Cbor::Map(vec![
                (Cbor::Text("rk".into()), Cbor::Bool(true)),
                (Cbor::Text("uv".into()), Cbor::Bool(true)),
            ]),
        ),
    ]);
    let made = call(&auth, 0x01, Some(make_req))?.ok_or("empty makeCredential")?;
    let ad = made
        .get_int(2)
        .and_then(|v| v.as_bytes())
        .ok_or("missing authData")?;
    if ad.len() < 55 || ad[..32] != sha256_bytes(b"example.com") || (ad[32] & 0x45) != 0x45 {
        return Err("invalid makeCredential authData header".into());
    }
    let id_len = u16::from_be_bytes([ad[53], ad[54]]) as usize;
    let cred_id = ad[55..55 + id_len].to_vec();
    let cose = cbor::decode(&ad[55 + id_len..]).map_err(|e| format!("cose decode: {}", e.0))?;
    let x = cose
        .get_int(-2)
        .and_then(|v| v.as_bytes())
        .ok_or("missing cose x")?;
    let y = cose
        .get_int(-3)
        .and_then(|v| v.as_bytes())
        .ok_or("missing cose y")?;
    let encoded_pt = EncodedPoint::from_affine_coordinates(x.into(), y.into(), false);
    let pub_key = VerifyingKey::from_encoded_point(&encoded_pt)
        .map_err(|e| format!("invalid P-256 public key: {e}"))?;

    // Verify Dynamic Island Touch ID event was atomically emitted
    let island_json: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&island_test_path)
            .map_err(|e| format!("island event missing: {e}"))?,
    )
    .map_err(|e| format!("island event parse: {e}"))?;
    if island_json["service"] != "chrome" || island_json["method"] != "touchid" {
        return Err("invalid island event payload".into());
    }

    // 3. Discoverable getAssertion (no allowList)
    let got = call(
        &auth,
        0x02,
        Some(Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Text("example.com".into())),
            (Cbor::Int(2), Cbor::Bytes(cdh.to_vec())),
        ])),
    )?
    .ok_or("empty getAssertion")?;
    let got_id = got
        .get_int(1)
        .and_then(|m| m.get_str("id"))
        .and_then(|v| v.as_bytes())
        .ok_or("missing cred id")?;
    let got_user = got
        .get_int(4)
        .and_then(|m| m.get_str("id"))
        .and_then(|v| v.as_bytes())
        .ok_or("missing user entity")?;
    if got_id != cred_id || got_user != b"user-1" {
        return Err("discoverable assertion id/user mismatch".into());
    }
    let got_ad = got
        .get_int(2)
        .and_then(|v| v.as_bytes())
        .ok_or("missing assertion authData")?;
    let got_sig = Signature::from_der(
        got.get_int(3)
            .and_then(|v| v.as_bytes())
            .ok_or("missing sig")?,
    )
    .map_err(|e| format!("bad DER sig: {e}"))?;
    let mut signed1 = got_ad.to_vec();
    signed1.extend_from_slice(&cdh);
    pub_key
        .verify(&signed1, &got_sig)
        .map_err(|e| format!("ECDSA verify 1 failed: {e}"))?;

    // 4. getAssertion with allowList + monotonic counter check
    let got2 = call(
        &auth,
        0x02,
        Some(Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Text("example.com".into())),
            (Cbor::Int(2), Cbor::Bytes(cdh.to_vec())),
            (
                Cbor::Int(3),
                Cbor::Array(vec![Cbor::Map(vec![
                    (Cbor::Text("id".into()), Cbor::Bytes(cred_id.clone())),
                    (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
                ])]),
            ),
        ])),
    )?
    .ok_or("empty getAssertion 2")?;
    let got2_ad = got2
        .get_int(2)
        .and_then(|v| v.as_bytes())
        .ok_or("missing assertion 2 authData")?;
    let got2_sig = Signature::from_der(
        got2.get_int(3)
            .and_then(|v| v.as_bytes())
            .ok_or("missing sig 2")?,
    )
    .map_err(|e| format!("bad DER sig 2: {e}"))?;
    let mut signed2 = got2_ad.to_vec();
    signed2.extend_from_slice(&cdh);
    pub_key
        .verify(&signed2, &got2_sig)
        .map_err(|e| format!("ECDSA verify 2 failed: {e}"))?;

    let cnt1 = u32::from_be_bytes([got_ad[33], got_ad[34], got_ad[35], got_ad[36]]);
    let cnt2 = u32::from_be_bytes([got2_ad[33], got2_ad[34], got2_ad[35], got2_ad[36]]);
    if cnt2 <= cnt1 {
        return Err(format!("counter did not advance: {cnt1} -> {cnt2}"));
    }

    // 4b. A silent probe (up: false) is answered without the finger, and says so in its flags
    let silent = Authenticator::new(Arc::clone(&store), Arc::new(|_, _| false));
    let probe = call(
        &silent,
        0x02,
        Some(Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Text("example.com".into())),
            (Cbor::Int(2), Cbor::Bytes(cdh.to_vec())),
            (
                Cbor::Int(3),
                Cbor::Array(vec![Cbor::Map(vec![
                    (Cbor::Text("id".into()), Cbor::Bytes(cred_id.clone())),
                    (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
                ])]),
            ),
            (
                Cbor::Int(5),
                Cbor::Map(vec![(Cbor::Text("up".into()), Cbor::Bool(false))]),
            ),
        ])),
    )?
    .ok_or("empty silent getAssertion")?;
    if probe.get_int(2).and_then(|v| v.as_bytes()).map(|ad| ad[32]) != Some(0) {
        return Err("a silent probe must not claim user presence".into());
    }

    // 5. Cross-origin isolation, credential exclusion, unsupported algorithm, PIN probe, cancel
    let expect_err = |cmd: u8, body: Cbor, expected: u8, cancel_flag: &AtomicBool| -> Result<(), String> {
        let mut req = vec![cmd];
        req.extend_from_slice(&cbor::encode(&body));
        let r = auth.handle(&req, cancel_flag, &ka);
        if r.first().copied() != Some(expected) {
            return Err(format!(
                "expected 0x{expected:02x}, got 0x{:02x}",
                r.first().copied().unwrap_or(0xff)
            ));
        }
        Ok(())
    };

    expect_err(
        0x02,
        Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Text("evil.test".into())),
            (Cbor::Int(2), Cbor::Bytes(cdh.to_vec())),
            (
                Cbor::Int(3),
                Cbor::Array(vec![Cbor::Map(vec![
                    (Cbor::Text("id".into()), Cbor::Bytes(cred_id.clone())),
                    (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
                ])]),
            ),
        ]),
        ERR_NO_CREDENTIALS,
        &cancel,
    )?;

    expect_err(
        0x01,
        Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Bytes(cdh.to_vec())),
            (
                Cbor::Int(2),
                Cbor::Map(vec![(
                    Cbor::Text("id".into()),
                    Cbor::Text("example.com".into()),
                )]),
            ),
            (
                Cbor::Int(3),
                Cbor::Map(vec![(
                    Cbor::Text("id".into()),
                    Cbor::Bytes(b"u2".to_vec()),
                )]),
            ),
            (
                Cbor::Int(4),
                Cbor::Array(vec![Cbor::Map(vec![
                    (Cbor::Text("alg".into()), Cbor::Int(-7)),
                    (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
                ])]),
            ),
            (
                Cbor::Int(5),
                Cbor::Array(vec![Cbor::Map(vec![
                    (Cbor::Text("id".into()), Cbor::Bytes(cred_id.clone())),
                    (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
                ])]),
            ),
        ]),
        ERR_CREDENTIAL_EXCLUDED,
        &cancel,
    )?;

    expect_err(
        0x01,
        Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Bytes(cdh.to_vec())),
            (
                Cbor::Int(2),
                Cbor::Map(vec![(Cbor::Text("id".into()), Cbor::Text("a.test".into()))]),
            ),
            (
                Cbor::Int(3),
                Cbor::Map(vec![(Cbor::Text("id".into()), Cbor::Bytes(b"u".to_vec()))]),
            ),
            (
                Cbor::Int(4),
                Cbor::Array(vec![Cbor::Map(vec![
                    (Cbor::Text("alg".into()), Cbor::Int(-257)),
                    (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
                ])]),
            ),
        ]),
        ERR_UNSUPPORTED_ALGORITHM,
        &cancel,
    )?;

    expect_err(
        0x02,
        Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Text("example.com".into())),
            (Cbor::Int(2), Cbor::Bytes(cdh.to_vec())),
            (Cbor::Int(6), Cbor::Bytes(Vec::new())),
        ]),
        ERR_PIN_NOT_SET,
        &cancel,
    )?;

    let cancelled = AtomicBool::new(true);
    expect_err(
        0x02,
        Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Text("example.com".into())),
            (Cbor::Int(2), Cbor::Bytes(cdh.to_vec())),
        ]),
        ERR_KEEPALIVE_CANCEL,
        &cancelled,
    )?;

    // 6. Multiple discoverable credentials + getNextAssertion (0x08)
    let make_second = Cbor::Map(vec![
        (Cbor::Int(1), Cbor::Bytes(cdh.to_vec())),
        (
            Cbor::Int(2),
            Cbor::Map(vec![(
                Cbor::Text("id".into()),
                Cbor::Text("example.com".into()),
            )]),
        ),
        (
            Cbor::Int(3),
            Cbor::Map(vec![
                (Cbor::Text("id".into()), Cbor::Bytes(b"user-2".to_vec())),
                (Cbor::Text("name".into()), Cbor::Text("second".into())),
                (
                    Cbor::Text("displayName".into()),
                    Cbor::Text("Second".into()),
                ),
            ]),
        ),
        (
            Cbor::Int(4),
            Cbor::Array(vec![Cbor::Map(vec![
                (Cbor::Text("alg".into()), Cbor::Int(-7)),
                (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
            ])]),
        ),
        (
            Cbor::Int(7),
            Cbor::Map(vec![(Cbor::Text("rk".into()), Cbor::Bool(true))]),
        ),
    ]);
    let _ = call(&auth, 0x01, Some(make_second))?;
    let multi = call(
        &auth,
        0x02,
        Some(Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Text("example.com".into())),
            (Cbor::Int(2), Cbor::Bytes(cdh.to_vec())),
        ])),
    )?
    .ok_or("empty multi getAssertion")?;
    if multi.get_int(5).and_then(|v| v.as_int()) != Some(2) {
        return Err("expected numberOfCredentials == 2".into());
    }
    let next = call(&auth, 0x08, None)?.ok_or("empty getNextAssertion")?;
    if next.get_int(4).is_none() {
        return Err("getNextAssertion missing user entity".into());
    }
    let after_end = auth.handle(&[0x08], &cancel, &ka);
    if after_end != [ERR_NOT_ALLOWED] {
        return Err("extra getNextAssertion should return ERR_NOT_ALLOWED".into());
    }

    // 7. Store survives restart
    let again = Authenticator::new(Arc::new(Store::open(tmp)?), Arc::clone(&fake_verify));
    let _ = call(
        &again,
        0x02,
        Some(Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Text("example.com".into())),
            (Cbor::Int(2), Cbor::Bytes(cdh.to_vec())),
        ])),
    )?;

    // 8. CTAPHID framing: INIT, then multi-packet CBOR makeCredential
    let sent: Arc<Mutex<Vec<[u8; 64]>>> = Arc::new(Mutex::new(Vec::new()));
    let sent_cl = Arc::clone(&sent);
    let hid = Hid::new(
        Arc::new(move |pkt| sent_cl.lock().unwrap().push(pkt)),
        Arc::clone(&auth),
    );

    let mut init_pkt = [0u8; 64];
    init_pkt[0..4].copy_from_slice(&BROADCAST);
    init_pkt[4] = 0x80 | CMD_INIT;
    init_pkt[5..7].copy_from_slice(&8u16.to_be_bytes());
    init_pkt[7..15].copy_from_slice(b"12345678");
    hid.packet(&init_pkt);

    let cid: [u8; 4] = {
        let pkts = sent.lock().unwrap();
        if pkts.is_empty() || &pkts[0][7..15] != b"12345678" || pkts[0][19] != 2 {
            return Err("CTAPHID INIT failed".into());
        }
        [pkts[0][15], pkts[0][16], pkts[0][17], pkts[0][18]]
    };
    sent.lock().unwrap().clear();

    let mut big = vec![0x01];
    big.extend_from_slice(&cbor::encode(&Cbor::Map(vec![
        (Cbor::Int(1), Cbor::Bytes(cdh.to_vec())),
        (
            Cbor::Int(2),
            Cbor::Map(vec![
                (
                    Cbor::Text("id".into()),
                    Cbor::Text("framing.test".into()),
                ),
                (Cbor::Text("name".into()), Cbor::Text("x".repeat(80))),
            ]),
        ),
        (
            Cbor::Int(3),
            Cbor::Map(vec![
                (Cbor::Text("id".into()), Cbor::Bytes(b"f".to_vec())),
                (Cbor::Text("name".into()), Cbor::Text("y".repeat(80))),
            ]),
        ),
        (
            Cbor::Int(4),
            Cbor::Array(vec![Cbor::Map(vec![
                (Cbor::Text("alg".into()), Cbor::Int(-7)),
                (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
            ])]),
        ),
    ])));

    let mut first = [0u8; 64];
    first[0..4].copy_from_slice(&cid);
    first[4] = 0x80 | CMD_CBOR;
    first[5..7].copy_from_slice(&(big.len() as u16).to_be_bytes());
    first[7..64].copy_from_slice(&big[..57]);
    hid.packet(&first);

    let mut offset = 57;
    let mut seq = 0u8;
    while offset < big.len() {
        let mut cont = [0u8; 64];
        cont[0..4].copy_from_slice(&cid);
        cont[4] = seq;
        let take = (big.len() - offset).min(59);
        cont[5..5 + take].copy_from_slice(&big[offset..offset + take]);
        hid.packet(&cont);
        offset += take;
        seq += 1;
    }

    for _ in 0..100 {
        if !sent.lock().unwrap().is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    let pkts = sent.lock().unwrap();
    // Note: packet 0 might be KEEPALIVE (0xBB) or CBOR response (0x90); find CBOR response
    let cbor_pkt = pkts
        .iter()
        .find(|p| p[4] == (0x80 | CMD_CBOR))
        .ok_or("missing CTAPHID CBOR reply")?;
    if cbor_pkt[0..4] != cid || cbor_pkt[7] != 0x00 {
        return Err("CTAPHID CBOR reply status failed".into());
    }

    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--selftest") {
        if let Err(e) = selftest() {
            log(&format!("selftest failed: {e}"));
            std::process::exit(1);
        }
        return;
    }

    // Chrome passes the address of the extension that asks.
    if args.iter().any(|a| a == "--browser" || a.starts_with("chrome-extension://")) {
        if let Err(e) = browser::relay() {
            log(&format!("the service cannot be reached: {e}"));
            std::process::exit(1);
        }
        std::process::exit(0); // the reader of stdin may still be waiting
    }

    if let Some(unknown) = args.first() {
        log(&format!("unknown argument {unknown} (known: --selftest, --browser)"));
        std::process::exit(2);
    }
    if browser::is_served() {
        log("already running");
        std::process::exit(1);
    }

    let store = match Store::open_with(data_dir(), |dir| seal::load_master(dir, &seal::SystemdCreds)) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            log(&format!("failed to open store: {e}"));
            std::process::exit(1);
        }
    };
    let auth = Arc::new(Authenticator::new(
        Arc::clone(&store),
        #[cfg(not(feature = "test-approve"))]
        Arc::new(|cancel, keepalive| fprint::fprintd_verify(cancel, keepalive)),
        #[cfg(feature = "test-approve")]
        Arc::new(|_, _| true),
    ));
    if let Err(e) = browser::listen(Arc::new(browser::Browser::new(Arc::clone(&auth), store))) {
        log(&format!("no browser socket: {e}"));
    }
    if let Err(e) = uhid::run_device(auth) {
        log(&format!("device stopped: {e}"));
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_end_to_end_selftest() {
        selftest().expect("end-to-end selftest must pass");
    }
}
