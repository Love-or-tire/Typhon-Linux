//! Error reports (docs/RUST-PLAN.md H2). Off until the user turns them on, and always shown to the
//! user first. No server has been chosen yet, so nothing here sends anything.

mod redact;

use std::fs;
use std::process::{Command, ExitCode};

const CONF: &str = "/etc/typhon/telemetry.conf";

/// `enabled = true` under `[telemetry]`; anything else, including no file, means off.
fn enabled(conf: &str) -> bool {
    let mut in_section = false;
    for line in conf.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('[') {
            in_section = section.trim_end_matches(']') == "telemetry";
        } else if let Some((key, value)) = line.split_once('=') {
            if in_section && key.trim() == "enabled" {
                return value.trim() == "true";
            }
        }
    }
    false
}

fn errors_of_this_boot() -> String {
    Command::new("journalctl")
        .args(["-p", "err", "-b", "-n", "50", "--no-pager", "-o", "cat"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn main() -> ExitCode {
    let user = std::env::var("USER").unwrap_or_default();
    let host = fs::read_to_string("/etc/hostname").unwrap_or_default();
    match std::env::args().nth(1).as_deref() {
        Some("status") => {
            let on = enabled(&fs::read_to_string(CONF).unwrap_or_default());
            println!("{}", if on { "on" } else { "off" });
            ExitCode::SUCCESS
        }
        Some("preview") => {
            let log = errors_of_this_boot();
            print!("{}", redact::redact(&log, &[&user, host.trim()]));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: tyhelp-report status|preview");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::enabled;

    #[test]
    fn reports_are_off_unless_turned_on() {
        assert!(!enabled(""));
        assert!(!enabled("[telemetry]\nenabled = false\n"));
        assert!(!enabled("[other]\nenabled = true\n"));
        assert!(enabled("[telemetry]\nenabled = true\n"));
    }
}
