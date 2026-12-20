use std::fs;
use std::process::Command;
use typhon_common::Result;

fn read_os_version() -> String {
    if let Ok(content) = fs::read_to_string("/etc/os-release") {
        for line in content.lines() {
            if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
                return val.trim_matches('"').to_string();
            }
        }
    }
    "Typhon Linux".to_string()
}

fn read_kernel_version() -> String {
    Command::new("uname")
        .arg("-r")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

fn read_sysmon_or_proc() -> (String, String, String) {
    if let Ok(raw) = fs::read_to_string("/dev/shm/typhon-sysmon.json") {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            let cpu = v.get("cpu").and_then(|x| x.as_u64()).map(|x| format!("{}%", x)).unwrap_or_else(|| "N/A".into());
            let ram = v.get("ram").and_then(|x| x.as_u64()).map(|x| format!("{}%", x)).unwrap_or_else(|| "N/A".into());
            let temp = v.get("temp").and_then(|x| x.as_i64()).map(|x| format!("{}°C", x)).unwrap_or_else(|| "N/A".into());
            return (cpu, ram, temp);
        }
    }
    ("N/A".into(), "N/A".into(), "N/A".into())
}

fn binary_status(name: &str) -> &'static str {
    Command::new("which")
        .arg(name)
        .output()
        .map(|o| if o.status.success() { "installed" } else { "missing" })
        .unwrap_or("missing")
}

pub async fn run(package: Option<String>) -> Result<()> {
    if let Some(pkg) = package {
        let out = Command::new("apt-cache").args(["show", &pkg]).output();
        match out {
            Ok(o) if o.status.success() => {
                print!("{}", String::from_utf8_lossy(&o.stdout));
            }
            _ => {
                println!("Package '{}' not found in apt cache.", pkg);
            }
        }
        return Ok(());
    }

    let os = read_os_version();
    let kernel = read_kernel_version();
    let (cpu, ram, temp) = read_sysmon_or_proc();
    println!("OS:           {}", os);
    println!("Kernel:       {}", kernel);
    println!("CPU / RAM:    {} / {} (Temp: {})", cpu, ram, temp);
    println!("typhon-hello: {}", binary_status("typhon-hello"));
    println!("typhon-help:  {}", binary_status("typhon-help"));
    Ok(())
}
