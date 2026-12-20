use std::ffi::{c_char, c_int, c_void, CStr};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const PAM_SUCCESS: c_int = 0;
const PAM_IGNORE: c_int = 25;
const PAM_SERVICE: c_int = 1;

const DEFAULT_EVENT_PATH: &str = "/dev/shm/isle-auth-event";
const MAX_PAM_ARGS: usize = 1024;

static PROCESS_SEQ: AtomicU64 = AtomicU64::new(0);

#[repr(C)]
pub struct pam_handle_t {
    _private: [u8; 0],
}

#[link(name = "pam")]
extern "C" {
    fn pam_get_item(
        pamh: *const pam_handle_t,
        item_type: c_int,
        item: *mut *const c_void,
    ) -> c_int;
}

/// Determines the Isle notification authentication method from the PAM service
/// name and module arguments.
fn classify_method<'a, I>(service: &str, args: I) -> &'static str
where
    I: IntoIterator<Item = &'a str>,
{
    if service == "gdm-fingerprint" || args.into_iter().any(|arg| arg == "method=touchid") {
        "touchid"
    } else {
        "password"
    }
}

/// Escapes a string as a JSON string literal (without surrounding quotes).
fn push_json_escaped(out: &mut String, input: &str) {
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
}

/// Formats the auth event payload expected by Isle's `fingerprint.js`.
fn format_auth_event_json(ts_ms: u64, seq: u64, service: &str, method: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(64 + service.len() + method.len());
    let _ = write!(out, "{{\"ts_ms\":{},\"seq\":{},\"service\":\"", ts_ms, seq);
    push_json_escaped(&mut out, service);
    out.push_str("\",\"method\":\"");
    push_json_escaped(&mut out, method);
    out.push_str("\"}\n");
    out
}

fn current_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Extracts an integer `"seq"` value from an existing auth event JSON file if present.
fn read_existing_seq(path: &Path) -> u64 {
    let Ok(text) = fs::read_to_string(path) else {
        return 0;
    };
    let Some(idx) = text.find("\"seq\"") else {
        return 0;
    };
    let rest = &text[idx + 5..];
    let Some(colon) = rest.find(':') else {
        return 0;
    };
    let after_colon = rest[colon + 1..].trim_start();
    let digits_len = after_colon
        .bytes()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if digits_len == 0 {
        return 0;
    }
    after_colon[..digits_len].parse::<u64>().unwrap_or(0)
}

/// Computes a strictly monotonic sequence number across both in-process calls
/// and separate PAM processes (using epoch ms as a lower bound so GNOME Shell's
/// `seq <= prevSeq` check never drops consecutive events across processes).
fn next_monotonic_seq(ts_ms: u64, existing_file_seq: u64) -> u64 {
    let floor = ts_ms.max(existing_file_seq.saturating_add(1));
    loop {
        let prev = PROCESS_SEQ.load(Ordering::Acquire);
        let next = floor.max(prev.saturating_add(1));
        if PROCESS_SEQ
            .compare_exchange_weak(prev, next, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            return next;
        }
    }
}

fn make_temp_path(target: &Path, seq: u64) -> PathBuf {
    let parent = target.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let base = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("isle-auth-event");
    parent.join(format!(".{}.tmp.{}.{}", base, process::id(), seq))
}

/// Atomically writes the JSON auth event to `target_path` using a temp file in the
/// same directory, `chmod 0644`, and `rename`.
fn write_auth_event_atomic(target_path: &Path, service: &str, method: &str) -> io::Result<u64> {
    let ts_ms = current_epoch_ms();
    let existing_seq = read_existing_seq(target_path);
    let seq = next_monotonic_seq(ts_ms, existing_seq);
    let payload = format_auth_event_json(ts_ms, seq, service, method);

    let tmp_path = make_temp_path(target_path, seq);
    let write_res = (|| -> io::Result<()> {
        let mut file: File = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(payload.as_bytes())?;
        file.flush()?;
        drop(file);
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o644))?;
        fs::rename(&tmp_path, target_path)?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }

    write_res.map(|()| seq)
}

unsafe fn read_pam_service(pamh: *const pam_handle_t) -> String {
    if pamh.is_null() {
        return String::new();
    }
    let mut item_ptr: *const c_void = std::ptr::null();
    let rc = pam_get_item(pamh, PAM_SERVICE, &mut item_ptr);
    if rc == PAM_SUCCESS && !item_ptr.is_null() {
        CStr::from_ptr(item_ptr as *const c_char)
            .to_string_lossy()
            .into_owned()
    } else {
        String::new()
    }
}

unsafe fn collect_pam_args(argc: c_int, argv: *const *const c_char) -> Vec<String> {
    if argc <= 0 || argv.is_null() {
        return Vec::new();
    }
    let count = (argc as usize).min(MAX_PAM_ARGS);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let ptr = *argv.add(i);
        if !ptr.is_null() {
            out.push(CStr::from_ptr(ptr).to_string_lossy().into_owned());
        }
    }
    out
}

fn notify_from_pam(pamh: *mut pam_handle_t, argc: c_int, argv: *const *const c_char) -> c_int {
    let res = panic::catch_unwind(AssertUnwindSafe(|| {
        let args = unsafe { collect_pam_args(argc, argv) };
        if pamh.is_null() {
            return PAM_IGNORE;
        }
        let service = unsafe { read_pam_service(pamh as *const pam_handle_t) };
        let method = classify_method(&service, args.iter().map(String::as_str));
        let _ = write_auth_event_atomic(Path::new(DEFAULT_EVENT_PATH), &service, method);
        PAM_IGNORE
    }));
    res.unwrap_or(PAM_IGNORE)
}

#[no_mangle]
pub extern "C" fn pam_sm_authenticate(
    pamh: *mut pam_handle_t,
    _flags: c_int,
    argc: c_int,
    argv: *const *const c_char,
) -> c_int {
    notify_from_pam(pamh, argc, argv)
}

#[no_mangle]
pub extern "C" fn pam_sm_setcred(
    _pamh: *mut pam_handle_t,
    _flags: c_int,
    _argc: c_int,
    _argv: *const *const c_char,
) -> c_int {
    panic::catch_unwind(|| PAM_IGNORE).unwrap_or(PAM_IGNORE)
}

#[no_mangle]
pub extern "C" fn pam_sm_open_session(
    pamh: *mut pam_handle_t,
    _flags: c_int,
    argc: c_int,
    argv: *const *const c_char,
) -> c_int {
    notify_from_pam(pamh, argc, argv)
}

#[no_mangle]
pub extern "C" fn pam_sm_close_session(
    _pamh: *mut pam_handle_t,
    _flags: c_int,
    _argc: c_int,
    _argv: *const *const c_char,
) -> c_int {
    panic::catch_unwind(|| PAM_IGNORE).unwrap_or(PAM_IGNORE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    fn temp_test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pam-isle-notify-test-{}-{}-{}",
            name,
            process::id(),
            current_epoch_ms()
        ));
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn classify_method_rules() {
        assert_eq!(classify_method("gdm-fingerprint", []), "touchid");
        assert_eq!(
            classify_method("sudo", ["quiet", "method=touchid"]),
            "touchid"
        );
        assert_eq!(classify_method("sudo", []), "password");
        assert_eq!(classify_method("gdm-password", ["method=password"]), "password");
        assert_eq!(classify_method("", []), "password");
    }

    #[test]
    fn json_format_and_escaping() {
        let json = format_auth_event_json(1734710167123, 42, "sudo", "password");
        assert_eq!(
            json,
            "{\"ts_ms\":1734710167123,\"seq\":42,\"service\":\"sudo\",\"method\":\"password\"}\n"
        );

        let escaped = format_auth_event_json(100, 1, "svc\"\\x\n\t", "touchid");
        assert_eq!(
            escaped,
            "{\"ts_ms\":100,\"seq\":1,\"service\":\"svc\\\"\\\\x\\n\\t\",\"method\":\"touchid\"}\n"
        );
    }

    #[test]
    fn atomic_write_permissions_and_monotonic_seq() {
        let dir = temp_test_dir("atomic");
        let target = dir.join("isle-auth-event");

        let seq1 = write_auth_event_atomic(&target, "sudo", "password").expect("first write");
        let meta = fs::metadata(&target).expect("metadata");
        assert_eq!(meta.permissions().mode() & 0o777, 0o644);

        let content1 = fs::read_to_string(&target).expect("read first");
        assert!(content1.contains(&format!("\"seq\":{},", seq1)));
        assert!(content1.contains("\"service\":\"sudo\""));
        assert!(content1.contains("\"method\":\"password\""));

        let seq2 =
            write_auth_event_atomic(&target, "gdm-fingerprint", "touchid").expect("second write");
        assert!(seq2 > seq1, "seq2 ({}) must be > seq1 ({})", seq2, seq1);

        let content2 = fs::read_to_string(&target).expect("read second");
        assert!(content2.contains(&format!("\"seq\":{},", seq2)));
        assert!(content2.contains("\"service\":\"gdm-fingerprint\""));
        assert!(content2.contains("\"method\":\"touchid\""));

        // Verify no leftover temp files remain in the directory.
        let entries: Vec<_> = fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["isle-auth-event".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_existing_seq_handles_valid_and_missing() {
        let dir = temp_test_dir("seq-parse");
        let target = dir.join("isle-auth-event");
        assert_eq!(read_existing_seq(&target), 0);

        fs::write(
            &target,
            "{\"ts_ms\":1700000000000,\"seq\":987654321,\"service\":\"sudo\",\"method\":\"password\"}\n",
        )
        .expect("write");
        assert_eq!(read_existing_seq(&target), 987654321);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pam_entrypoints_are_null_safe_and_return_ignore() {
        let arg = CString::new("method=touchid").unwrap();
        let argv = [arg.as_ptr()];
        assert_eq!(
            pam_sm_authenticate(std::ptr::null_mut(), 0, 1, argv.as_ptr()),
            PAM_IGNORE
        );
        assert_eq!(
            pam_sm_setcred(std::ptr::null_mut(), 0, 0, std::ptr::null()),
            PAM_IGNORE
        );
        assert_eq!(
            pam_sm_open_session(std::ptr::null_mut(), 0, 0, std::ptr::null()),
            PAM_IGNORE
        );
        assert_eq!(
            pam_sm_close_session(std::ptr::null_mut(), 0, 0, std::ptr::null()),
            PAM_IGNORE
        );
    }
}
