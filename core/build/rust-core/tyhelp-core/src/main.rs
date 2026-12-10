use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn run_capture(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn run_stream(program: &str, args: &[&str]) -> i32 {
    let mut child = match Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Lỗi thực thi: {e}");
            return 1;
        }
    };
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            println!("{line}");
        }
    }
    child.wait().ok().and_then(|s| s.code()).unwrap_or(1)
}

fn read_battery() -> (String, String) {
    for bat in ["BAT0", "BAT1"] {
        let base = format!("/sys/class/power_supply/{bat}");
        if let Ok(cap) = fs::read_to_string(format!("{base}/capacity")) {
            let status = fs::read_to_string(format!("{base}/status"))
                .unwrap_or_else(|_| "Unknown".into())
                .trim()
                .to_string();
            let health = match (
                fs::read_to_string(format!("{base}/energy_full")),
                fs::read_to_string(format!("{base}/energy_full_design")),
            ) {
                (Ok(f), Ok(d)) => {
                    let fv: f64 = f.trim().parse().unwrap_or(0.0);
                    let dv: f64 = d.trim().parse().unwrap_or(1.0);
                    if dv > 0.0 {
                        format!("{:.0}%", (fv / dv * 100.0).min(100.0))
                    } else {
                        "Tốt".into()
                    }
                }
                _ => "Tốt".into(),
            };
            return (format!("{}% ({status})", cap.trim()), health);
        }
    }
    ("Nguồn điện trực tiếp".into(), "Không có pin".into())
}

fn read_disk_root() -> String {
    let out = run_capture("df", &["-h", "/"]);
    out.lines()
        .nth(1)
        .map(|ln| {
            let p: Vec<&str> = ln.split_whitespace().collect();
            if p.len() >= 5 {
                format!("Đã dùng {} / {} ({})", p[2], p[1], p[4])
            } else {
                ln.to_string()
            }
        })
        .unwrap_or_else(|| "Không rõ".into())
}

fn read_mem() -> String {
    let out = run_capture("free", &["-h"]);
    out.lines()
        .nth(1)
        .map(|ln| {
            let p: Vec<&str> = ln.split_whitespace().collect();
            if p.len() >= 3 {
                format!("{} / {}", p[2], p[1])
            } else {
                ln.to_string()
            }
        })
        .unwrap_or_else(|| "Không rõ".into())
}

fn cmd_diagnose() {
    let (bat, bat_health) = read_battery();
    let disk = read_disk_root();
    let mem = read_mem();

    // Check failed systemd units (system + user)
    let failed_sys = run_capture("systemctl", &["--failed", "--no-legend", "--plain"]);
    let failed_usr = run_capture(
        "systemctl",
        &["--user", "--failed", "--no-legend", "--plain"],
    );

    // Check broken dpkg packages
    let dpkg_audit = run_capture("dpkg", &["--audit"]);

    // Check DNS AdGuard status
    let dns = run_capture("resolvectl", &["status"]);
    let adblock_ok = dns.contains("94.140.14.14") || dns.contains("adguard");

    // Check recent error logs (last 12 critical/error lines)
    let logs = run_capture(
        "journalctl",
        &[
            "-p",
            "err",
            "-b",
            "-n",
            "12",
            "--no-pager",
            "--output=short",
        ],
    );

    let mut issues: Vec<String> = Vec::new();
    if !dpkg_audit.is_empty() {
        issues.push("Phát hiện gói cài đặt bị gián đoạn (có thể tự sửa 1-chạm).".into());
    }
    if !failed_sys.is_empty() {
        issues.push(format!(
            "Dịch vụ hệ thống lỗi: {}",
            failed_sys.lines().next().unwrap_or("")
        ));
    }
    if !failed_usr.is_empty() {
        issues.push(format!(
            "Dịch vụ nền lỗi: {}",
            failed_usr.lines().next().unwrap_or("")
        ));
    }
    if !adblock_ok {
        issues.push("DNS chặn quảng cáo Typhon chưa kích hoạt.".into());
    }

    let issues_json: Vec<String> = issues
        .iter()
        .map(|s| format!("\"{}\"", json_escape(s)))
        .collect();

    println!(
        "{{\"battery\":\"{}\",\"battery_health\":\"{}\",\"disk\":\"{}\",\"memory\":\"{}\",\"adblock_dns\":{},\"issues\":[{}],\"recent_logs\":\"{}\"}}",
        json_escape(&bat),
        json_escape(&bat_health),
        json_escape(&disk),
        json_escape(&mem),
        adblock_ok,
        issues_json.join(","),
        json_escape(&logs)
    );
}

fn cmd_repair(action: &str) -> i32 {
    match action {
        "packages" => {
            let script = "dpkg --configure -a && apt-get install -f -y && apt-get autoremove -y";
            run_stream("pkexec", &["bash", "-c", script])
        }
        "network" => {
            let script =
                "systemctl restart systemd-resolved NetworkManager && resolvectl flush-caches";
            run_stream("pkexec", &["bash", "-c", script])
        }
        "services" => {
            let _ = run_stream(
                "systemctl",
                &[
                    "--user",
                    "restart",
                    "airdrop-byhand.service",
                    "isled.service",
                    "power-guard.service",
                ],
            );
            0
        }
        "cleanup" => {
            let script = "apt-get clean && journalctl --vacuum-time=5d && rm -rf /tmp/typhon-tmp-*";
            run_stream("pkexec", &["bash", "-c", script])
        }
        "full-auto" => {
            let _ = run_stream(
                "systemctl",
                &[
                    "--user",
                    "restart",
                    "airdrop-byhand.service",
                    "isled.service",
                    "power-guard.service",
                ],
            );
            let script = "dpkg --configure -a && apt-get install -f -y && systemctl restart systemd-resolved && resolvectl flush-caches && apt-get clean && journalctl --vacuum-time=5d";
            run_stream("pkexec", &["bash", "-c", script])
        }
        other => {
            eprintln!("Hành động sửa chữa không hợp lệ: {other}");
            2
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: tyhelp-core <diagnose|repair> [action]");
        std::process::exit(2);
    }
    match args[1].as_str() {
        "diagnose" => cmd_diagnose(),
        "repair" => {
            let act = args.get(2).map(String::as_str).unwrap_or("full-auto");
            std::process::exit(cmd_repair(act));
        }
        _ => std::process::exit(2),
    }
}
