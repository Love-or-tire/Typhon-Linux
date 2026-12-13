//! Read-only health report. Needs no privileges.

use serde::Serialize;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Serialize, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub status: String,
    /// Full charge as a share of the design capacity, when the firmware reports both.
    pub health_percent: Option<u8>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub battery: Option<Battery>,
    pub disk: String,
    pub memory: String,
    pub failed_units: Vec<String>,
    pub broken_packages: bool,
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

pub fn battery(sysfs: &Path) -> Option<Battery> {
    ["BAT0", "BAT1"].iter().find_map(|name| {
        let dir = sysfs.join(name);
        let percent = read_trimmed(&dir.join("capacity"))?.parse().ok()?;
        let number = |file: &str| read_trimmed(&dir.join(file))?.parse::<f64>().ok();
        let health_percent = [
            ("energy_full", "energy_full_design"),
            ("charge_full", "charge_full_design"),
        ]
        .iter()
        .find_map(|(full, design)| {
            let (full, design) = (number(full)?, number(design)?);
            (design > 0.0).then(|| (full / design * 100.0).min(100.0).round() as u8)
        });
        Some(Battery {
            percent,
            status: read_trimmed(&dir.join("status")).unwrap_or_else(|| "Unknown".into()),
            health_percent,
        })
    })
}

/// "used / total" from the data line of `df -h /` or `free -h`.
pub fn used_of_total(output: &str, total: usize, used: usize) -> String {
    let fields: Vec<&str> = output
        .lines()
        .nth(1)
        .map(|line| line.split_whitespace().collect())
        .unwrap_or_default();
    match (fields.get(used), fields.get(total)) {
        (Some(used), Some(total)) => format!("{used} / {total}"),
        _ => "?".into(),
    }
}

/// Unit names from `systemctl --failed --no-legend --plain`.
pub fn unit_names(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

fn capture(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn run() -> Report {
    Report {
        battery: battery(Path::new("/sys/class/power_supply")),
        disk: used_of_total(&capture("df", &["-h", "/"]), 1, 2),
        memory: used_of_total(&capture("free", &["-h"]), 1, 2),
        failed_units: unit_names(&capture(
            "systemctl",
            &["--failed", "--no-legend", "--plain"],
        )),
        broken_packages: !capture("dpkg", &["--audit"]).trim().is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_battery_health_from_either_counter_family() {
        let root = std::env::temp_dir().join(format!("tyhelpd-bat-{}", std::process::id()));
        let bat = root.join("BAT0");
        fs::create_dir_all(&bat).unwrap();
        for (file, value) in [
            ("capacity", "55"),
            ("status", "Charging"),
            ("charge_full", "40"),
            ("charge_full_design", "50"),
        ] {
            fs::write(bat.join(file), format!("{value}\n")).unwrap();
        }
        let found = battery(&root).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.percent, 55);
        assert_eq!(found.health_percent, Some(80));
    }

    #[test]
    fn parses_df_and_systemctl_output() {
        let df = "Filesystem Size Used Avail Use% Mounted on\n/dev/x 196G 93G 94G 50% /\n";
        assert_eq!(used_of_total(df, 1, 2), "93G / 196G");
        assert_eq!(used_of_total("", 1, 2), "?");
        assert_eq!(
            unit_names("a.service loaded failed failed A\nb.timer loaded failed failed B\n"),
            ["a.service", "b.timer"]
        );
    }
}
