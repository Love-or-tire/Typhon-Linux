//! Health report of the machine (was `tyhelp-core diagnose` and the TyHelp window).

use std::fs;
use std::process::Command;
use typhon_common::Result;

fn output(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// Used and total memory in GiB, from the text of `/proc/meminfo`.
fn memory(meminfo: &str) -> Option<(f64, f64)> {
    let field = |name: &str| {
        let line = meminfo.lines().find(|l| l.starts_with(name))?;
        line.split_whitespace().nth(1)?.parse::<f64>().ok()
    };
    let total = field("MemTotal:")?;
    let available = field("MemAvailable:")?;
    let gib = 1024.0 * 1024.0;
    Some(((total - available) / gib, total / gib))
}

fn battery() -> Option<String> {
    ["BAT0", "BAT1"].iter().find_map(|bat| {
        let base = format!("/sys/class/power_supply/{bat}");
        let read = |f: &str| fs::read_to_string(format!("{base}/{f}")).ok();
        Some(format!(
            "{}% ({})",
            read("capacity")?.trim(),
            read("status")?.trim()
        ))
    })
}

pub async fn run(wait: bool) -> Result<()> {
    println!(
        "Pin:       {}",
        battery().unwrap_or_else(|| "không có pin".into())
    );
    let disk = output("df", &["-h", "--output=used,size,pcent", "/"]);
    let disk: Vec<&str> = disk
        .lines()
        .nth(1)
        .unwrap_or("")
        .split_whitespace()
        .collect();
    if let [used, size, percent] = disk[..] {
        println!("Ổ đĩa:     đã dùng {used} / {size} ({percent})");
    }
    if let Some((used, total)) = memory(&fs::read_to_string("/proc/meminfo")?) {
        println!("Bộ nhớ:    {used:.1} / {total:.1} GiB");
    }

    let mut issues = Vec::new();
    for (label, args) in [
        (
            "Dịch vụ hệ thống lỗi",
            &["--failed", "--no-legend", "--plain"][..],
        ),
        (
            "Dịch vụ người dùng lỗi",
            &["--user", "--failed", "--no-legend", "--plain"][..],
        ),
    ] {
        for line in output("systemctl", args).lines() {
            let unit = line.split_whitespace().next().unwrap_or(line);
            issues.push(format!("{label}: {unit}"));
        }
    }
    if !output("dpkg", &["--audit"]).is_empty() {
        issues.push("Có gói cài dở: chạy `typhon fix packages`".into());
    }
    if issues.is_empty() {
        println!("Không phát hiện vấn đề.");
    } else {
        for issue in issues {
            println!("! {issue}");
        }
    }
    super::pause(wait);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_meminfo() {
        let (used, total) =
            super::memory("MemTotal: 4194304 kB\nMemFree: 1 kB\nMemAvailable: 1048576 kB\n")
                .unwrap();
        assert_eq!((used, total), (3.0, 4.0));
    }
}
