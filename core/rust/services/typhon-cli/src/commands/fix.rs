//! Named repairs (was `tyhelp-core repair`, `tyhelp.py` and the `telemetry-toggle` script).
//! Root work is a fixed list of commands, run by `pkexec typhon fix-root <name>`; no shell.

use std::fs;
use std::process::Command;
use typhon_common::{Result, TyphonError};

const TELEMETRY_CONF: &str = "/etc/typhon/telemetry.conf";
const SELF: &str = "/usr/bin/typhon";

type Steps = &'static [&'static [&'static str]];

/// The commands behind each root action. Nothing here comes from the caller.
pub fn root_steps(name: &str) -> Option<Steps> {
    Some(match name {
        "packages" => &[
            &["/usr/bin/dpkg", "--configure", "-a"],
            &["/usr/bin/apt-get", "install", "-f", "-y"],
        ],
        "network" => &[
            &[
                "/usr/bin/systemctl",
                "restart",
                "systemd-resolved",
                "NetworkManager",
            ],
            &["/usr/bin/resolvectl", "flush-caches"],
        ],
        "cleanup" => &[
            &["/usr/bin/apt-get", "clean"],
            &["/usr/bin/journalctl", "--vacuum-time=7d"],
        ],
        "telemetry-on" => &[&[
            "/usr/bin/systemctl",
            "enable",
            "--now",
            "tyhelp-telemetry.timer",
        ]],
        "telemetry-off" => &[&[
            "/usr/bin/systemctl",
            "disable",
            "--now",
            "tyhelp-telemetry.timer",
        ]],
        _ => return None,
    })
}

/// Sets `enabled = …`, adding the section if the file has none.
pub fn set_enabled(conf: &str, on: bool) -> String {
    let line = format!("enabled = {on}");
    let mut found = false;
    let mut out: Vec<String> = conf
        .lines()
        .map(|l| {
            let is_key = l.trim_start().strip_prefix("enabled");
            if is_key.is_some_and(|rest| rest.trim_start().starts_with('=')) {
                found = true;
                line.clone()
            } else {
                l.to_owned()
            }
        })
        .collect();
    if !found {
        out.extend(["[telemetry]".to_owned(), line]);
    }
    out.join("\n") + "\n"
}

fn run_step(argv: &[&str]) -> Result<()> {
    let status = Command::new(argv[0]).args(&argv[1..]).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(TyphonError::package(format!(
            "`{}` failed: {status}",
            argv.join(" ")
        )))
    }
}

/// Runs as root, started by pkexec.
pub async fn root(name: String) -> Result<()> {
    let steps = root_steps(&name)
        .ok_or_else(|| TyphonError::InvalidArgument(format!("unknown repair `{name}`")))?;
    if let Some(value) = name.strip_prefix("telemetry-") {
        let old = fs::read_to_string(TELEMETRY_CONF).unwrap_or_default();
        fs::create_dir_all("/etc/typhon")?;
        fs::write(TELEMETRY_CONF, set_enabled(&old, value == "on"))?;
    }
    steps.iter().try_for_each(|argv| run_step(argv))
}

fn elevate(name: &str) -> Result<()> {
    run_step(&["/usr/bin/pkexec", SELF, "fix-root", name])
}

/// Services of the user's own session; no root needed.
fn restart_user_services() -> Result<()> {
    for unit in ["airdrop-byhand.service", "isled.service"] {
        let _ = Command::new("systemctl")
            .args(["--user", "try-restart", unit])
            .status();
    }
    Ok(())
}

pub async fn run(action: String, wait: bool) -> Result<()> {
    let result = match action.as_str() {
        "services" => restart_user_services(),
        "full-auto" => restart_user_services()
            .and_then(|()| elevate("packages"))
            .and_then(|()| elevate("network"))
            .and_then(|()| elevate("cleanup")),
        "packages" | "network" | "cleanup" => elevate(&action),
        _ => Err(TyphonError::InvalidArgument(format!(
            "unknown repair `{action}`"
        ))),
    };
    if result.is_ok() {
        println!("Xong: {action}");
    }
    super::pause(wait);
    result
}

pub async fn telemetry(state: String) -> Result<()> {
    match state.as_str() {
        "on" => elevate("telemetry-on"),
        "off" => elevate("telemetry-off"),
        _ => {
            let conf = fs::read_to_string(TELEMETRY_CONF).unwrap_or_default();
            let on = conf.lines().any(|l| l.replace(' ', "") == "enabled=true");
            println!(
                "Gửi báo cáo lỗi tự động: {}",
                if on { "bật" } else { "tắt" }
            );
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_repairs_have_commands() {
        for name in [
            "packages",
            "network",
            "cleanup",
            "telemetry-on",
            "telemetry-off",
        ] {
            for step in root_steps(name).unwrap() {
                assert!(step[0].starts_with("/usr/bin/"), "{step:?}");
            }
        }
        assert!(root_steps("rm -rf /").is_none());
        assert!(root_steps("services").is_none());
    }

    #[test]
    fn edits_the_telemetry_switch() {
        assert_eq!(
            set_enabled("[telemetry]\nenabled = true\nurl=x", false),
            "[telemetry]\nenabled = false\nurl=x\n"
        );
        assert_eq!(set_enabled("", true), "[telemetry]\nenabled = true\n");
    }
}
