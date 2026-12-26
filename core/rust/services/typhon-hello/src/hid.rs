// SPDX-License-Identifier: GPL-3.0-or-later
//! CTAPHID 64-byte packet framing, reassembly, channel allocation, CANCEL, and async CBOR worker.

use crate::ctap::{missed, Authenticator, ERR_KEEPALIVE_CANCEL};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const BROADCAST: [u8; 4] = [0xff, 0xff, 0xff, 0xff];

pub const CMD_PING: u8 = 0x01;
#[allow(dead_code)]
pub const CMD_MSG: u8 = 0x03;
pub const CMD_LOCK: u8 = 0x04;
pub const CMD_INIT: u8 = 0x06;
pub const CMD_WINK: u8 = 0x08;
pub const CMD_CBOR: u8 = 0x10;
pub const CMD_CANCEL: u8 = 0x11;
pub const CMD_KEEPALIVE: u8 = 0x3B;
pub const CMD_ERROR: u8 = 0x3F;

pub const HID_ERR_INVALID_CMD: u8 = 0x01;
pub const HID_ERR_INVALID_SEQ: u8 = 0x04;
pub const HID_ERR_CHANNEL_BUSY: u8 = 0x06;
pub const HID_ERR_INVALID_CHANNEL: u8 = 0x0B;

/// How long "no passkey here" is held back: time enough to use a phone instead.
const MISSED_WAIT: Duration = Duration::from_secs(120);

pub type WritePacketFn = dyn Fn([u8; 64]) + Send + Sync;

struct ChannelBuf {
    cmd: u8,
    len: usize,
    data: Vec<u8>,
    seq: u8,
}

struct HidState {
    channels: HashMap<[u8; 4], ChannelBuf>,
    next_cid: u32,
}

pub struct Hid {
    inner: Arc<HidInner>,
}

struct HidInner {
    write_packet: Arc<WritePacketFn>,
    auth: Arc<Authenticator>,
    state: Mutex<HidState>,
    cancels: Mutex<HashMap<[u8; 4], Arc<AtomicBool>>>,
    out_lock: Mutex<()>,
    busy: AtomicBool,
}

impl Hid {
    pub fn new(write_packet: Arc<WritePacketFn>, auth: Arc<Authenticator>) -> Self {
        Self {
            inner: Arc::new(HidInner {
                write_packet,
                auth,
                state: Mutex::new(HidState {
                    channels: HashMap::new(),
                    next_cid: 1,
                }),
                cancels: Mutex::new(HashMap::new()),
                out_lock: Mutex::new(()),
                busy: AtomicBool::new(false),
            }),
        }
    }

    /// The last program that had the key open has gone, perhaps without a word.
    pub fn cancel_all(&self) {
        let cancels = self.inner.cancels.lock().unwrap_or_else(|e| e.into_inner());
        cancels.values().for_each(|c| c.store(true, Ordering::Relaxed));
    }

    #[allow(dead_code)]
    pub fn send(&self, cid: [u8; 4], cmd: u8, data: &[u8]) {
        self.inner.send(cid, cmd, data);
    }

    pub fn packet(&self, p: &[u8]) {
        if p.len() < 7 {
            return;
        }
        let cid: [u8; 4] = [p[0], p[1], p[2], p[3]];
        let b = p[4];

        let completed = if (b & 0x80) != 0 {
            let cmd = b & 0x7F;
            let length = u16::from_be_bytes([p[5], p[6]]) as usize;
            if cmd == CMD_CANCEL {
                if let Some(ev) = self
                    .inner
                    .cancels
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&cid)
                {
                    ev.store(true, Ordering::Relaxed);
                }
                return;
            }
            if cid == BROADCAST && cmd != CMD_INIT {
                self.inner.error(cid, HID_ERR_INVALID_CHANNEL);
                return;
            }
            let avail = p.len().saturating_sub(7).min(57);
            let take = length.min(avail);
            let mut buf = Vec::with_capacity(length.min(2048));
            buf.extend_from_slice(&p[7..7 + take]);

            if buf.len() >= length {
                let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                state.channels.remove(&cid);
                buf.truncate(length);
                Some((cmd, buf))
            } else {
                let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                state.channels.insert(
                    cid,
                    ChannelBuf {
                        cmd,
                        len: length,
                        data: buf,
                        seq: 0,
                    },
                );
                None
            }
        } else {
            let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(ch) = state.channels.get_mut(&cid) else {
                return;
            };
            if b != ch.seq {
                state.channels.remove(&cid);
                drop(state);
                self.inner.error(cid, HID_ERR_INVALID_SEQ);
                return;
            }
            ch.seq = ch.seq.wrapping_add(1) & 0x7F;
            let rem = ch.len.saturating_sub(ch.data.len());
            let avail = p.len().saturating_sub(5).min(59);
            let take = rem.min(avail);
            ch.data.extend_from_slice(&p[5..5 + take]);

            if ch.data.len() >= ch.len {
                let finished = state.channels.remove(&cid).expect("channel exists");
                let mut data = finished.data;
                data.truncate(finished.len);
                Some((finished.cmd, data))
            } else {
                None
            }
        };

        if let Some((cmd, data)) = completed {
            self.message(cid, cmd, data);
        }
    }

    fn message(&self, cid: [u8; 4], cmd: u8, data: Vec<u8>) {
        match cmd {
            CMD_INIT => {
                let new_cid = if cid == BROADCAST {
                    let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    let allocated = state.next_cid.to_be_bytes();
                    state.next_cid = state.next_cid.wrapping_add(1);
                    if state.next_cid == 0 || state.next_cid == u32::MAX {
                        state.next_cid = 1;
                    }
                    allocated
                } else {
                    cid
                };
                let caps = 0x04 | 0x08; // CAPFLAG_CBOR | CAPFLAG_NMSG
                let mut reply = Vec::with_capacity(17);
                let nonce_len = data.len().min(8);
                reply.extend_from_slice(&data[..nonce_len]);
                if nonce_len < 8 {
                    reply.resize(8, 0);
                }
                reply.extend_from_slice(&new_cid);
                reply.extend_from_slice(&[2, 1, 0, 0, caps]);
                self.inner.send(cid, CMD_INIT, &reply);
            }
            CMD_PING => {
                self.inner.send(cid, CMD_PING, &data);
            }
            CMD_WINK | CMD_LOCK => {
                self.inner.send(cid, cmd, &[]);
            }
            CMD_CBOR => {
                let inner = Arc::clone(&self.inner);
                thread::spawn(move || {
                    inner.run_cbor(cid, &data);
                });
            }
            _ => {
                self.inner.error(cid, HID_ERR_INVALID_CMD);
            }
        }
    }
}

impl HidInner {
    fn send(&self, cid: [u8; 4], cmd: u8, data: &[u8]) {
        let _guard = self.out_lock.lock().unwrap_or_else(|e| e.into_inner());
        let len_be = (data.len() as u16).to_be_bytes();

        let mut first = [0u8; 64];
        first[0..4].copy_from_slice(&cid);
        first[4] = 0x80 | cmd;
        first[5..7].copy_from_slice(&len_be);
        let first_chunk = data.len().min(57);
        first[7..7 + first_chunk].copy_from_slice(&data[..first_chunk]);
        (self.write_packet)(first);

        let mut offset = first_chunk;
        let mut seq: u8 = 0;
        while offset < data.len() {
            let mut pkt = [0u8; 64];
            pkt[0..4].copy_from_slice(&cid);
            pkt[4] = seq;
            let chunk = (data.len() - offset).min(59);
            pkt[5..5 + chunk].copy_from_slice(&data[offset..offset + chunk]);
            (self.write_packet)(pkt);
            offset += chunk;
            seq = (seq + 1) & 0x7F;
        }
    }

    fn error(&self, cid: [u8; 4], code: u8) {
        self.send(cid, CMD_ERROR, &[code]);
    }

    fn run_cbor(&self, cid: [u8; 4], data: &[u8]) {
        if self
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            self.error(cid, HID_ERR_CHANNEL_BUSY);
            return;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        self.cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(cid, Arc::clone(&cancel));

        let last_ka = Mutex::new(None::<Instant>);
        let keepalive = || {
            let now = Instant::now();
            let mut guard = last_ka.lock().unwrap_or_else(|e| e.into_inner());
            let should_send = match *guard {
                None => true,
                Some(prev) => now.duration_since(prev) > Duration::from_millis(100),
            };
            if should_send {
                *guard = Some(now);
                drop(guard);
                self.send(cid, CMD_KEEPALIVE, &[0x02]); // STATUS_UPNEEDED
            }
        };

        let mut response = self.auth.handle(data, &cancel, &keepalive);
        self.busy.store(false, Ordering::Release);
        // A real key waits for a touch before it says so. An answer at once makes Chrome drop the whole request, along
        // with the phone or the other key the user was about to use. Neither the sensor nor the key is held meanwhile.
        if missed(data, &response) {
            let until = Instant::now() + MISSED_WAIT;
            while Instant::now() < until && !cancel.load(Ordering::Relaxed) {
                keepalive();
                thread::sleep(Duration::from_millis(50));
            }
            if cancel.load(Ordering::Relaxed) {
                response = vec![ERR_KEEPALIVE_CANCEL];
            }
        }
        self.send(cid, CMD_CBOR, &response);

        self.cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&cid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use rand_core::{OsRng, RngCore};

    fn make_test_auth() -> (Arc<Authenticator>, std::path::PathBuf) {
        let mut rnd = [0u8; 6];
        OsRng.fill_bytes(&mut rnd);
        let dir = std::env::temp_dir().join(format!(
            "typhon-hello-hid-{}",
            hex::encode(rnd)
        ));
        let store = Arc::new(Store::open(&dir).unwrap());
        let auth = Arc::new(Authenticator::new(
            store,
            Arc::new(|_c, _ka| true),
        ));
        (auth, dir)
    }

    #[test]
    fn a_missing_passkey_is_not_reported_at_once() {
        use crate::cbor::{encode, Cbor};
        let (auth, dir) = make_test_auth();
        let sent: Arc<Mutex<Vec<[u8; 64]>>> = Arc::default();
        let out = Arc::clone(&sent);
        let hid = Hid::new(Arc::new(move |p| out.lock().unwrap().push(p)), auth);
        let ask = |cid: [u8; 4], up: bool| {
            let body = encode(&Cbor::Map(vec![
                (Cbor::Int(1), Cbor::Text("x.t".into())),
                (Cbor::Int(2), Cbor::Bytes(vec![0; 32])),
                (Cbor::Int(5), Cbor::Map(vec![(Cbor::Text("up".into()), Cbor::Bool(up))])),
            ]));
            let mut p = [0u8; 64];
            p[..4].copy_from_slice(&cid);
            p[4] = 0x80 | CMD_CBOR;
            p[6] = body.len() as u8 + 1;
            p[7] = 0x02;
            p[8..8 + body.len()].copy_from_slice(&body);
            hid.packet(&p);
            thread::sleep(Duration::from_millis(300));
        };
        let answer = |cid: [u8; 4]| {
            sent.lock().unwrap().iter().find(|p| p[..4] == cid && p[4] != (0x80 | CMD_KEEPALIVE)).map(|p| (p[4] & 0x7f, p[7]))
        };
        ask([0, 0, 0, 1], true);
        assert_eq!(answer([0, 0, 0, 1]), None);
        ask([0, 0, 0, 2], false); // a probe is answered at once, also while the other one waits
        assert_eq!(answer([0, 0, 0, 2]), Some((CMD_CBOR, crate::ctap::ERR_NO_CREDENTIALS)));
        hid.cancel_all();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(answer([0, 0, 0, 1]), Some((CMD_CBOR, ERR_KEEPALIVE_CANCEL)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ping_init_and_error_handling() {
        let (auth, dir) = make_test_auth();
        let sent: Arc<Mutex<Vec<[u8; 64]>>> = Arc::new(Mutex::new(Vec::new()));
        let sent_cl = Arc::clone(&sent);
        let hid = Hid::new(
            Arc::new(move |pkt| sent_cl.lock().unwrap().push(pkt)),
            auth,
        );

        // Broadcast non-INIT -> ERR_INVALID_CHANNEL (0x0B)
        let mut bad_bcast = [0u8; 64];
        bad_bcast[0..4].copy_from_slice(&BROADCAST);
        bad_bcast[4] = 0x80 | CMD_PING;
        hid.packet(&bad_bcast);
        {
            let pkts = sent.lock().unwrap();
            assert_eq!(pkts.len(), 1);
            assert_eq!(pkts[0][4], 0x80 | CMD_ERROR);
            assert_eq!(pkts[0][7], HID_ERR_INVALID_CHANNEL);
        }
        sent.lock().unwrap().clear();

        // Broadcast INIT -> allocates channel 0x00000001
        let mut init = [0u8; 64];
        init[0..4].copy_from_slice(&BROADCAST);
        init[4] = 0x80 | CMD_INIT;
        init[5..7].copy_from_slice(&8u16.to_be_bytes());
        init[7..15].copy_from_slice(b"ABCDEFGH");
        hid.packet(&init);
        let cid: [u8; 4] = {
            let pkts = sent.lock().unwrap();
            assert_eq!(pkts.len(), 1);
            assert_eq!(&pkts[0][7..15], b"ABCDEFGH");
            assert_eq!(pkts[0][19], 2); // CTAPHID protocol version 2
            assert_eq!(pkts[0][23], 0x0C); // CAPFLAG_CBOR | CAPFLAG_NMSG
            [pkts[0][15], pkts[0][16], pkts[0][17], pkts[0][18]]
        };
        assert_eq!(cid, [0, 0, 0, 1]);
        sent.lock().unwrap().clear();

        // Multi-packet PING (100 bytes) + sequence check
        let payload: Vec<u8> = (0u8..100).collect();
        let mut p1 = [0u8; 64];
        p1[0..4].copy_from_slice(&cid);
        p1[4] = 0x80 | CMD_PING;
        p1[5..7].copy_from_slice(&100u16.to_be_bytes());
        p1[7..64].copy_from_slice(&payload[..57]);
        hid.packet(&p1);

        let mut p2 = [0u8; 64];
        p2[0..4].copy_from_slice(&cid);
        p2[4] = 0; // seq 0
        p2[5..5 + 43].copy_from_slice(&payload[57..100]);
        hid.packet(&p2);

        {
            let pkts = sent.lock().unwrap();
            assert_eq!(pkts.len(), 2);
            assert_eq!(pkts[0][4], 0x80 | CMD_PING);
            assert_eq!(u16::from_be_bytes([pkts[0][5], pkts[0][6]]), 100);
            assert_eq!(&pkts[0][7..64], &payload[..57]);
            assert_eq!(pkts[1][4], 0);
            assert_eq!(&pkts[1][5..48], &payload[57..100]);
        }
        sent.lock().unwrap().clear();

        // Bad sequence number -> ERR_INVALID_SEQ (0x04)
        hid.packet(&p1);
        let mut bad_seq = p2;
        bad_seq[4] = 5; // expected 0
        hid.packet(&bad_seq);
        {
            let pkts = sent.lock().unwrap();
            assert_eq!(pkts.len(), 1);
            assert_eq!(pkts[0][4], 0x80 | CMD_ERROR);
            assert_eq!(pkts[0][7], HID_ERR_INVALID_SEQ);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
