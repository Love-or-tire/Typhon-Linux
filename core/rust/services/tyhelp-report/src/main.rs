//! Typhon OS automatic diagnostic & error telemetry (`tyhelp-report`).
//! Enabled by default out of the box (`/etc/typhon/telemetry.conf`); users can turn it off anytime
//! in Typhon Help / Settings (`telemetry-toggle off`). Sends privacy-redacted summaries to the
//! Typhon LOG Apps Script receiver (0h GMT daily timer).

mod redact;

use std::fs;
use std::io::Write;
use std::process::{Command, ExitCode, Stdio};

const CONF: &str = "/etc/typhon/telemetry.conf";
const DEFAULT_ENDPOINT: &str = "https://script.google.com/macros/s/AKfycbzdoV7l5T0B23ArwtNDDx17sGr6-yVXnxJOg-0LTCETMFHkxsWbbpbi568IObeb8kbbYg/exec";

/// Factory default is ON (`true`) unless `[telemetry]` explicitly sets `enabled = false`.
fn enabled(conf: &str) -> bool {
    let mut in_section = false;
    for line in conf.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('[') {
            in_section = section.trim_end_matches(']') == "telemetry";
        } else if let Some((key, value)) = line.split_once('=') {
            if in_section && key.trim() == "enabled" {
                return value.trim() != "false";
            }
        }
    }
    true
}

fn endpoint(conf: &str) -> String {
    let mut in_section = false;
    for line in conf.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('[') {
            in_section = section.trim_end_matches(']') == "telemetry";
        } else if let Some((key, value)) = line.split_once('=') {
            if in_section && key.trim() == "endpoint" && !value.trim().is_empty() {
                return value.trim().to_string();
            }
        }
    }
    DEFAULT_ENDPOINT.to_string()
}

fn cmd_out(prog: &str, args: &[&str]) -> String {
    Command::new(prog)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn errors_of_this_boot() -> String {
    cmd_out("journalctl", &["-p", "err", "-b", "-n", "50", "--no-pager", "-o", "cat"])
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

/// Login and full names of the people on this machine. As a system service $USER is not theirs.
fn account_names(passwd: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in passwd.lines() {
        let f: Vec<&str> = line.split(':').collect();
        let person = f.get(2).and_then(|u| u.parse::<u32>().ok()).is_some_and(|u| (1000..60000).contains(&u));
        if person {
            names.push(f[0].to_string());
            names.extend(f.get(4).and_then(|g| g.split(',').next()).map(str::to_string));
        }
    }
    names.retain(|n| n.len() > 1);
    // The longest first: "ann" inside "annabel" must not leave a rest of it behind.
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    names.dedup();
    names
}

fn redact_log(log: &str, host: &str) -> String {
    let names = account_names(&fs::read_to_string("/etc/passwd").unwrap_or_default());
    let secrets: Vec<&str> = names.iter().map(String::as_str).chain([host.trim()]).collect();
    redact::redact(log, &secrets)
}

fn build_payload(host: &str) -> String {
    let virt = cmd_out("systemd-detect-virt", &[]);
    let machine_type = if virt.is_empty() || virt == "none" {
        "Máy thật"
    } else {
        "Máy ảo"
    };
    let os = fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "Typhon Linux 1.1.1".to_string());
    let kernel = cmd_out("uname", &["-r"]);
    let dual_boot = if fs::metadata("/boot/efi/EFI/Microsoft").is_ok() {
        "Cài song song"
    } else if machine_type == "Máy ảo" {
        "Không áp dụng"
    } else {
        "Đơn hệ điều hành"
    };
    let cpu = fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim() == "model name").map(|(_, v)| v.trim().to_string()))
        })
        .unwrap_or_else(|| "Unknown CPU".to_string());
    let raw_errors = errors_of_this_boot();
    let redacted = redact_log(&raw_errors, host);
    let has_errors = !redacted.trim().is_empty();
    let status = if has_errors { "Cảnh báo" } else { "Bình thường" };
    let details = if has_errors {
        redacted.lines().take(12).collect::<Vec<_>>().join(" | ")
    } else {
        "Gửi log định kỳ thành công".to_string()
    };

    format!(
        "{{\"event\":\"telemetry\",\"hostname\":\"{}\",\"machineType\":\"{}\",\"os\":\"{}\",\"dualBoot\":\"{}\",\"device\":\"{}\",\"driver\":\"Kernel {}\",\"schedule\":\"0h GMT\",\"status\":\"{}\",\"details\":\"{}\"}}",
        json_escape(host.trim()),
        json_escape(machine_type),
        json_escape(&os),
        json_escape(dual_boot),
        json_escape(&cpu),
        json_escape(&kernel),
        json_escape(status),
        json_escape(&details),
    )
}

/// Posts the report, over https only, redirects included. No "-X POST": Apps Script takes the report and
/// answers with a redirect that has to be fetched with GET. A second POST there gives 405, which looked like
/// a failure, so the same report went out again every 15 minutes. The text goes through stdin: arguments
/// can be read by everybody in ps.
fn send(url: &str, payload: &str) -> bool {
    let child = Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "-m", "20"])
        .args(["-H", "Content-Type: text/plain; charset=utf-8", "--data-binary", "@-", "--url", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes());
    }
    child.wait().is_ok_and(|s| s.success())
}

fn main() -> ExitCode {
    let host = fs::read_to_string("/etc/hostname").unwrap_or_else(|_| "typhon".to_string());
    let conf = fs::read_to_string(CONF).unwrap_or_default();

    match std::env::args().nth(1).as_deref() {
        Some("status") => {
            println!("{}", if enabled(&conf) { "on" } else { "off" });
            ExitCode::SUCCESS
        }
        Some("preview") => {
            let log = errors_of_this_boot();
            print!("{}", redact_log(&log, &host));
            ExitCode::SUCCESS
        }
        Some("send") => {
            if !enabled(&conf) {
                return ExitCode::SUCCESS;
            }
            if send(&endpoint(&conf), &build_payload(&host)) {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        _ => {
            eprintln!("usage: tyhelp-report status|preview|send");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{account_names, enabled, endpoint, send, DEFAULT_ENDPOINT};

    #[test]
    fn nothing_is_sent_without_https() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        assert!(!send(&format!("http://{}/exec", server.local_addr().unwrap()), "report"));
        assert!(server.accept().is_err(), "it connected");
    }

    #[test]
    fn names_of_people_only() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\nann:x:1000:1000:Ann Lee,,,:/home/ann:/bin/sh\nnobody:x:65534:65534:nobody:/:/bin/false\n";
        assert_eq!(account_names(passwd), ["Ann Lee", "ann"]);
    }

    #[test]
    fn reports_are_on_by_default_and_respect_opt_out() {
        assert!(enabled(""));
        assert!(enabled("[other]\nenabled = false\n"));
        assert!(enabled("[telemetry]\nenabled = true\n"));
        assert!(!enabled("[telemetry]\nenabled = false\n"));
    }

    #[test]
    fn endpoint_uses_default_or_override() {
        assert_eq!(endpoint(""), DEFAULT_ENDPOINT);
        assert_eq!(
            endpoint("[telemetry]\nendpoint = https://example.test/hook\n"),
            "https://example.test/hook"
        );
    }
}
