// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux `/dev/uhid` virtual USB FIDO2 security key transport (`UHID_CREATE2`, `UHID_INPUT2`, `UHID_OUTPUT`, `UHID_GET_REPORT`).

use crate::ctap::Authenticator;
use crate::hid::Hid;
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const HID_DESCRIPTOR: [u8; 34] = [
    0x06, 0xD0, 0xF1, // usage page: FIDO alliance
    0x09, 0x01, // usage: CTAPHID
    0xA1, 0x01, // collection: application
    0x09, 0x20, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x40, 0x81, 0x02, // input, 64 bytes
    0x09, 0x21, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x40, 0x91, 0x02, // output, 64 bytes
    0xC0,
];

pub const UHID_DESTROY: u32 = 1;
pub const UHID_CLOSE: u32 = 5;
pub const UHID_OUTPUT: u32 = 6;
pub const UHID_GET_REPORT: u32 = 9;
pub const UHID_GET_REPORT_REPLY: u32 = 10;
pub const UHID_CREATE2: u32 = 11;
pub const UHID_INPUT2: u32 = 12;
pub const UHID_SET_REPORT: u32 = 13;
pub const UHID_SET_REPORT_REPLY: u32 = 14;

const BUS_USB: u16 = 0x03;
const VENDOR_ID: u32 = 0x1209;
const PRODUCT_ID: u32 = 0x7E11;

static STOP_FLAG: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_sig: libc::c_int) {
    STOP_FLAG.store(true, Ordering::Relaxed);
}

pub fn build_create2_packet() -> Vec<u8> {
    // struct uhid_event { __u32 type; struct uhid_create2_req create2; } = 4 + 4376 = 4380 bytes
    let mut buf = vec![0u8; 4380];
    buf[0..4].copy_from_slice(&UHID_CREATE2.to_le_bytes());
    let name = b"Typhon Hello";
    buf[4..4 + name.len()].copy_from_slice(name);
    let phys = b"typhon-hello";
    buf[132..132 + phys.len()].copy_from_slice(phys);
    let uniq = b"typhon-hello-0";
    buf[196..196 + uniq.len()].copy_from_slice(uniq);

    // Offset 260: rd_size(u16), bus(u16), vendor(u32), product(u32), version(u32), country(u32)
    buf[260..262].copy_from_slice(&(HID_DESCRIPTOR.len() as u16).to_le_bytes());
    buf[262..264].copy_from_slice(&BUS_USB.to_le_bytes());
    buf[264..268].copy_from_slice(&VENDOR_ID.to_le_bytes());
    buf[268..272].copy_from_slice(&PRODUCT_ID.to_le_bytes());
    buf[272..276].copy_from_slice(&1u32.to_le_bytes());
    buf[276..280].copy_from_slice(&0u32.to_le_bytes());
    buf[280..280 + HID_DESCRIPTOR.len()].copy_from_slice(&HID_DESCRIPTOR);
    buf
}

pub fn build_input2_packet(report: &[u8; 64]) -> [u8; 70] {
    let mut buf = [0u8; 70];
    buf[0..4].copy_from_slice(&UHID_INPUT2.to_le_bytes());
    buf[4..6].copy_from_slice(&64u16.to_le_bytes());
    buf[6..70].copy_from_slice(report);
    buf
}

fn write_all_fd(fd: libc::c_int, mut buf: &[u8]) -> Result<(), std::io::Error> {
    while !buf.is_empty() {
        let rc = unsafe { libc::write(fd, buf.as_ptr().cast(), buf.len()) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        if rc == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "uhid write returned 0",
            ));
        }
        buf = &buf[rc as usize..];
    }
    Ok(())
}

pub fn run_device(auth: Arc<Authenticator>) -> Result<(), String> {
    let dev_path = CString::new("/dev/uhid").expect("valid cstr");
    let fd = unsafe { libc::open(dev_path.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(format!(
            "open /dev/uhid: {}",
            std::io::Error::last_os_error()
        ));
    }

    struct FdGuard(libc::c_int);
    impl Drop for FdGuard {
        fn drop(&mut self) {
            let destroy = UHID_DESTROY.to_le_bytes();
            let _ = write_all_fd(self.0, &destroy);
            unsafe {
                libc::close(self.0);
            }
        }
    }
    let _guard = FdGuard(fd);

    let create_pkt = build_create2_packet();
    write_all_fd(fd, &create_pkt).map_err(|e| format!("write UHID_CREATE2: {e}"))?;

    let write_lock = Arc::new(Mutex::new(()));
    let write_lock_cl = Arc::clone(&write_lock);
    let hid = Hid::new(
        Arc::new(move |packet: [u8; 64]| {
            let frame = build_input2_packet(&packet);
            let _g = write_lock_cl.lock().unwrap_or_else(|e| e.into_inner());
            let _ = write_all_fd(fd, &frame);
        }),
        auth,
    );

    STOP_FLAG.store(false, Ordering::Relaxed);
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = on_signal as *const () as usize;
        libc::sigemptyset(&mut sa.sa_mask);
        sa.sa_flags = 0;
        libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
    }

    println!("typhon-hello: virtual security key ready");

    let mut ev_buf = [0u8; 4380];
    while !STOP_FLAG.load(Ordering::Relaxed) {
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let prc = unsafe { libc::poll(&mut pfd, 1, 500) };
        if prc < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("poll /dev/uhid: {err}"));
        }
        if prc == 0 || (pfd.revents & libc::POLLIN) == 0 {
            continue;
        }

        ev_buf.fill(0);
        let n = unsafe { libc::read(fd, ev_buf.as_mut_ptr().cast(), ev_buf.len()) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("read /dev/uhid: {err}"));
        }
        if (n as usize) < 4 {
            continue;
        }

        let kind = u32::from_le_bytes([ev_buf[0], ev_buf[1], ev_buf[2], ev_buf[3]]);
        match kind {
            UHID_OUTPUT => {
                let size = u16::from_le_bytes([ev_buf[4100], ev_buf[4101]]) as usize;
                let capped = size.min(4096);
                let report = &ev_buf[4..4 + capped];
                if capped == 65 {
                    // Leading 0x00 report ID byte stripped
                    hid.packet(&report[1..65]);
                } else if capped >= 7 {
                    let slice_end = capped.min(64);
                    hid.packet(&report[..slice_end]);
                }
            }
            UHID_CLOSE => hid.cancel_all(),
            UHID_GET_REPORT => {
                // struct uhid_get_report_reply_req { __u32 id; __u16 err; __u16 size; ... }
                let rid = [ev_buf[4], ev_buf[5], ev_buf[6], ev_buf[7]];
                let mut reply = [0u8; 12];
                reply[0..4].copy_from_slice(&UHID_GET_REPORT_REPLY.to_le_bytes());
                reply[4..8].copy_from_slice(&rid);
                reply[8..10].copy_from_slice(&(libc::EIO as u16).to_le_bytes());
                reply[10..12].copy_from_slice(&0u16.to_le_bytes());
                let _g = write_lock.lock().unwrap_or_else(|e| e.into_inner());
                let _ = write_all_fd(fd, &reply);
            }
            UHID_SET_REPORT => {
                // struct uhid_set_report_reply_req { __u32 id; __u16 err; }
                let rid = [ev_buf[4], ev_buf[5], ev_buf[6], ev_buf[7]];
                let mut reply = [0u8; 10];
                reply[0..4].copy_from_slice(&UHID_SET_REPORT_REPLY.to_le_bytes());
                reply[4..8].copy_from_slice(&rid);
                reply[8..10].copy_from_slice(&(libc::EIO as u16).to_le_bytes());
                let _g = write_lock.lock().unwrap_or_else(|e| e.into_inner());
                let _ = write_all_fd(fd, &reply);
            }
            _ => {}
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create2_and_input2_layout_matches_linux_uhid_abi() {
        let pkt = build_create2_packet();
        assert_eq!(pkt.len(), 4380);
        assert_eq!(u32::from_le_bytes([pkt[0], pkt[1], pkt[2], pkt[3]]), 11);
        assert_eq!(&pkt[4..16], b"Typhon Hello");
        assert_eq!(&pkt[132..144], b"typhon-hello");
        assert_eq!(&pkt[196..210], b"typhon-hello-0");
        assert_eq!(u16::from_le_bytes([pkt[260], pkt[261]]), 34);
        assert_eq!(u16::from_le_bytes([pkt[262], pkt[263]]), 3);
        assert_eq!(
            u32::from_le_bytes([pkt[264], pkt[265], pkt[266], pkt[267]]),
            0x1209
        );
        assert_eq!(
            u32::from_le_bytes([pkt[268], pkt[269], pkt[270], pkt[271]]),
            0x7E11
        );
        assert_eq!(&pkt[280..280 + 34], &HID_DESCRIPTOR);

        let report = [0x5Au8; 64];
        let in2 = build_input2_packet(&report);
        assert_eq!(in2.len(), 70);
        assert_eq!(u32::from_le_bytes([in2[0], in2[1], in2[2], in2[3]]), 12);
        assert_eq!(u16::from_le_bytes([in2[4], in2[5]]), 64);
        assert_eq!(&in2[6..70], &report);
    }
}
