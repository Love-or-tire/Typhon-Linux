// SPDX-License-Identifier: GPL-3.0-or-later
//! Fingerprint verification via `net.reactivated.Fprint` D-Bus (with retry/queue when claimed)
//! and atomic Dynamic Island Touch ID event notification (`/dev/shm/isle-web-auth-event`).

use crate::log;
use async_io::Timer;
use futures_lite::future::race;
use futures_lite::StreamExt;
use serde::Serialize;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, MatchRule, MessageStream};

const UV_TIMEOUT: Duration = Duration::from_secs(300);
const UV_TRIES: usize = 10;

const FPRINT_SERVICE: &str = "net.reactivated.Fprint";
const FPRINT_MANAGER_PATH: &str = "/net/reactivated/Fprint/Manager";
const FPRINT_MANAGER_IFACE: &str = "net.reactivated.Fprint.Manager";
const FPRINT_DEVICE_IFACE: &str = "net.reactivated.Fprint.Device";

static LAST_EVENT_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize)]
struct IsleWebAuthEvent<'a> {
    service: &'a str,
    method: &'a str,
    ts_ms: u64,
    seq: u64,
}

pub fn emit_island_touchid() {
    emit_island_touchid_to(Path::new("/dev/shm/isle-web-auth-event"));
}

pub fn emit_island_touchid_to(target: &Path) {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1);

    // Ensure strictly monotonic `seq` even across rapid back-to-back verifications in the same millisecond
    let mut seq = now_ms;
    let _ = LAST_EVENT_SEQ.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |prev| {
        if now_ms <= prev {
            seq = prev + 1;
        } else {
            seq = now_ms;
        }
        Some(seq)
    });

    let payload = match serde_json::to_vec(&IsleWebAuthEvent {
        service: "chrome",
        method: "touchid",
        ts_ms: now_ms,
        seq,
    }) {
        Ok(b) => b,
        Err(_) => return,
    };

    let Some(parent) = target.parent() else {
        return;
    };
    let tmp = parent.join(format!(
        ".isle-web-auth-event.{}.{}",
        std::process::id(),
        seq
    ));
    if fs::write(&tmp, &payload).is_ok() {
        let _ = fs::rename(&tmp, target);
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptOutcome {
    Matched,
    NoMatch,
    AlreadyClaimed,
    CancelledOrTimedOut,
    Fatal,
}

pub fn classify_fprint_error(err_msg: &str) -> AttemptOutcome {
    let lower = err_msg.to_ascii_lowercase();
    if err_msg.contains("AlreadyInUse")
        || lower.contains("already claimed")
        || lower.contains("already in use")
        || lower.contains("already being used")
    {
        AttemptOutcome::AlreadyClaimed
    } else {
        AttemptOutcome::Fatal
    }
}

pub fn fprintd_verify(cancel: &AtomicBool, keepalive: &dyn Fn()) -> bool {
    if std::env::var("TYPHON_HELLO_FAKE_UV").as_deref() == Ok("1") {
        emit_island_touchid();
        return true;
    }

    let deadline = Instant::now() + UV_TIMEOUT;
    async_io::block_on(verify_loop_dbus(cancel, keepalive, deadline))
}

async fn verify_loop_dbus(
    cancel: &AtomicBool,
    keepalive: &dyn Fn(),
    deadline: Instant,
) -> bool {
    let conn = match Connection::system().await {
        Ok(c) => c,
        Err(e) => {
            log(&format!("fprintd D-Bus unavailable: {e}"));
            return false;
        }
    };

    let mut tries = 0usize;
    while tries < UV_TRIES {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            return false;
        }
        keepalive();

        match verify_once_dbus(&conn, cancel, keepalive, deadline).await {
            AttemptOutcome::Matched => {
                emit_island_touchid();
                return true;
            }
            AttemptOutcome::AlreadyClaimed => {
                // Another consumer (sudo, polkit, lockscreen) currently claims the sensor:
                // wait & queue cleanly instead of burning a retry or failing.
                for _ in 0..5 {
                    if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
                        return false;
                    }
                    keepalive();
                    Timer::after(Duration::from_millis(100)).await;
                }
            }
            AttemptOutcome::NoMatch => {
                tries += 1;
            }
            AttemptOutcome::CancelledOrTimedOut | AttemptOutcome::Fatal => {
                return false;
            }
        }
    }
    false
}

enum WaitTick {
    Status(String, bool),
    Tick,
    BusClosed,
}

async fn verify_once_dbus(
    conn: &Connection,
    cancel: &AtomicBool,
    keepalive: &dyn Fn(),
    deadline: Instant,
) -> AttemptOutcome {
    let dev_reply = match conn
        .call_method(
            Some(FPRINT_SERVICE),
            FPRINT_MANAGER_PATH,
            Some(FPRINT_MANAGER_IFACE),
            "GetDefaultDevice",
            &(),
        )
        .await
    {
        Ok(r) => r,
        Err(e) => {
            log(&format!("fprintd GetDefaultDevice -> {e}"));
            return classify_fprint_error(&e.to_string());
        }
    };

    let dev_path: OwnedObjectPath = match dev_reply.body().deserialize() {
        Ok(p) => p,
        Err(e) => {
            log(&format!("fprintd device path decode -> {e}"));
            return AttemptOutcome::Fatal;
        }
    };

    let rule = match MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(FPRINT_SERVICE)
        .and_then(|b| b.interface(FPRINT_DEVICE_IFACE))
        .and_then(|b| b.member("VerifyStatus"))
        .and_then(|b| b.path(dev_path.as_str()))
    {
        Ok(b) => b.build(),
        Err(_) => return AttemptOutcome::Fatal,
    };

    let mut stream = match MessageStream::for_match_rule(rule, conn, Some(32)).await {
        Ok(s) => s,
        Err(e) => {
            log(&format!("fprintd signal subscribe -> {e}"));
            return AttemptOutcome::Fatal;
        }
    };

    if let Err(e) = conn
        .call_method(
            Some(FPRINT_SERVICE),
            dev_path.as_str(),
            Some(FPRINT_DEVICE_IFACE),
            "Claim",
            &("",),
        )
        .await
    {
        let msg = e.to_string();
        log(&format!("fprintd Claim -> {msg}"));
        return classify_fprint_error(&msg);
    }

    if let Err(e) = conn
        .call_method(
            Some(FPRINT_SERVICE),
            dev_path.as_str(),
            Some(FPRINT_DEVICE_IFACE),
            "VerifyStart",
            &("any",),
        )
        .await
    {
        let msg = e.to_string();
        log(&format!("fprintd VerifyStart -> {msg}"));
        let _ = conn
            .call_method(
                Some(FPRINT_SERVICE),
                dev_path.as_str(),
                Some(FPRINT_DEVICE_IFACE),
                "Release",
                &(),
            )
            .await;
        return classify_fprint_error(&msg);
    }

    let outcome = loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            break AttemptOutcome::CancelledOrTimedOut;
        }
        keepalive();

        let ev = race(
            async {
                Timer::after(Duration::from_millis(100)).await;
                WaitTick::Tick
            },
            async {
                loop {
                    match stream.next().await {
                        Some(Ok(msg)) => {
                            if let Ok((res, done)) = msg.body().deserialize::<(String, bool)>() {
                                return WaitTick::Status(res, done);
                            }
                        }
                        Some(Err(_)) => continue,
                        None => return WaitTick::BusClosed,
                    }
                }
            },
        )
        .await;

        match ev {
            WaitTick::Tick => continue,
            WaitTick::BusClosed => break AttemptOutcome::Fatal,
            WaitTick::Status(result, done) => {
                log(&format!("fprintd VerifyStatus -> {result} (done={done})"));
                if result == "verify-match" {
                    break AttemptOutcome::Matched;
                } else if result == "verify-no-match" {
                    break AttemptOutcome::NoMatch;
                } else if result == "verify-disconnected" || result == "verify-unknown-error" {
                    break AttemptOutcome::Fatal;
                } else if done {
                    // Other terminal status
                    break AttemptOutcome::NoMatch;
                }
                // Non-terminal retry hints (verify-retry-scan, verify-swipe-too-short,
                // verify-finger-not-centered, verify-remove-and-retry, verify-too-fast):
                // verification remains active in fprintd, continue waiting!
            }
        }
    };

    let _ = conn
        .call_method(
            Some(FPRINT_SERVICE),
            dev_path.as_str(),
            Some(FPRINT_DEVICE_IFACE),
            "VerifyStop",
            &(),
        )
        .await;
    let _ = conn
        .call_method(
            Some(FPRINT_SERVICE),
            dev_path.as_str(),
            Some(FPRINT_DEVICE_IFACE),
            "Release",
            &(),
        )
        .await;

    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand_core::{OsRng, RngCore};

    #[test]
    fn classify_claimed_device_errors() {
        assert_eq!(
            classify_fprint_error(
                "net.reactivated.Fprint.Error.AlreadyInUse: Device was already claimed"
            ),
            AttemptOutcome::AlreadyClaimed
        );
        assert_eq!(
            classify_fprint_error("GDBus.Error: Device was already claimed"),
            AttemptOutcome::AlreadyClaimed
        );
        assert_eq!(
            classify_fprint_error("net.reactivated.Fprint.Error.NoEnrolledPrints: No prints"),
            AttemptOutcome::Fatal
        );
        assert_eq!(
            classify_fprint_error("net.reactivated.Fprint.Error.NoSuchDevice: No device"),
            AttemptOutcome::Fatal
        );
    }

    #[test]
    fn atomic_island_touchid_event_json() {
        let mut rnd = [0u8; 6];
        OsRng.fill_bytes(&mut rnd);
        let path = std::env::temp_dir().join(format!(
            "isle-web-auth-event-test-{}",
            hex::encode(rnd)
        ));
        emit_island_touchid_to(&path);
        let raw = fs::read_to_string(&path).unwrap();
        let val: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(val["service"], "chrome");
        assert_eq!(val["method"], "touchid");
        let seq1 = val["seq"].as_u64().unwrap();
        let ts1 = val["ts_ms"].as_u64().unwrap();
        assert!(ts1 > 1_700_000_000_000);
        assert!(seq1 >= ts1);

        // Rapid second emit must strictly increment seq
        emit_island_touchid_to(&path);
        let val2: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(val2["seq"].as_u64().unwrap() > seq1);

        let _ = fs::remove_file(&path);
    }
}
