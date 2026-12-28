use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const OUTPUT_PATH: &str = "/dev/shm/typhon-sysmon.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CpuTimes {
    total: u64,
    idle: u64,
}

fn parse_proc_stat(content: &str) -> Option<CpuTimes> {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("cpu ") {
            let nums: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<u64>().ok())
                .collect();
            if nums.len() >= 4 {
                let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
                let total: u64 = nums.iter().sum();
                return Some(CpuTimes { total, idle });
            }
        }
    }
    None
}

fn calc_cpu_percent(prev: CpuTimes, curr: CpuTimes) -> u64 {
    let total_diff = curr.total.saturating_sub(prev.total);
    let idle_diff = curr.idle.saturating_sub(prev.idle);
    if total_diff == 0 {
        return 0;
    }
    let active = total_diff.saturating_sub(idle_diff);
    ((active * 100) / total_diff).min(100)
}

fn parse_meminfo_percent(content: &str) -> Option<u64> {
    let mut mem_total: Option<u64> = None;
    let mut mem_available: Option<u64> = None;
    let mut mem_free: Option<u64> = None;

    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            mem_total = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            mem_available = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(rest) = line.strip_prefix("MemFree:") {
            mem_free = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        }
    }

    let total = mem_total?;
    if total == 0 {
        return Some(0);
    }
    let avail = mem_available.or(mem_free).unwrap_or(0);
    let used = total.saturating_sub(avail);
    Some(((used * 100) / total).min(100))
}

fn read_cpu_temp_celsius() -> i64 {
    // 1. Try /sys/class/thermal/thermal_zone*/temp
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("thermal_zone") {
                let temp_path = entry.path().join("temp");
                if let Ok(val) = fs::read_to_string(&temp_path) {
                    if let Ok(millideg) = val.trim().parse::<i64>() {
                        if millideg > 0 {
                            return millideg / 1000;
                        }
                    }
                }
            }
        }
    }

    // 2. Fallback to /sys/class/hwmon/hwmon*/temp*_input
    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        for entry in entries.flatten() {
            if let Ok(files) = fs::read_dir(entry.path()) {
                for file in files.flatten() {
                    let fname = file.file_name();
                    let fname_str = fname.to_string_lossy();
                    if fname_str.starts_with("temp") && fname_str.ends_with("_input") {
                        if let Ok(val) = fs::read_to_string(file.path()) {
                            if let Ok(millideg) = val.trim().parse::<i64>() {
                                if millideg > 0 {
                                    return millideg / 1000;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    0
}

fn read_cpu_times() -> Option<CpuTimes> {
    fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|s| parse_proc_stat(&s))
}

fn read_ram_percent() -> u64 {
    fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| parse_meminfo_percent(&s))
        .unwrap_or(0)
}

/// /dev/shm is open to everybody and this runs as root. A temporary name that can be guessed can be taken
/// in advance: by a link (written through) or by a directory (in the way for good). So it is random.
fn write_new(output: &Path, data: &[u8]) -> io::Result<()> {
    let random = fs::read_to_string("/proc/sys/kernel/random/uuid")?;
    let tmp = output.with_extension(random.trim());
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&tmp)?;
    let mut done = file.write_all(data).and_then(|()| fs::rename(&tmp, output));
    if done.is_err() && fs::symlink_metadata(output).is_ok_and(|m| m.is_dir()) {
        // Somebody's directory has our name: aside with it, whatever it holds.
        let aside = output.with_extension(format!("{}.aside", random.trim()));
        done = fs::rename(output, aside).and_then(|()| fs::rename(&tmp, output));
    }
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

fn write_atomic_json(cpu: u64, ram: u64, temp: i64) -> io::Result<()> {
    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();

    let json = format!(
        "{{\"cpu\":{},\"ram\":{},\"temp\":{},\"ts_ms\":{}}}\n",
        cpu, ram, temp, ts_ms
    );

    if Path::new("/dev/shm").exists() {
        write_new(Path::new(OUTPUT_PATH), json.as_bytes())?;
    }
    Ok(())
}

fn print_help() {
    println!("typhon-sysmond - Lightweight system monitor daemon for Typhon Linux");
    println!("Usage: typhon-sysmond [OPTIONS]");
    println!("Options:");
    println!("  --once    Sample once, write {}, and exit", OUTPUT_PATH);
    println!("  --help    Show this help message");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }

    let once = args.iter().any(|a| a == "--once");

    let mut prev_cpu = read_cpu_times().unwrap_or(CpuTimes { total: 0, idle: 0 });
    if once {
        thread::sleep(Duration::from_millis(100));
        let curr_cpu = read_cpu_times().unwrap_or(prev_cpu);
        let cpu = calc_cpu_percent(prev_cpu, curr_cpu);
        let ram = read_ram_percent();
        let temp = read_cpu_temp_celsius();
        if let Err(e) = write_atomic_json(cpu, ram, temp) {
            eprintln!("typhon-sysmond: failed to write {}: {}", OUTPUT_PATH, e);
            std::process::exit(1);
        }
        return;
    }

    loop {
        thread::sleep(Duration::from_secs(1));
        let curr_cpu = read_cpu_times().unwrap_or(prev_cpu);
        let cpu = calc_cpu_percent(prev_cpu, curr_cpu);
        prev_cpu = curr_cpu;

        let ram = read_ram_percent();
        let temp = read_cpu_temp_celsius();

        if let Err(e) = write_atomic_json(cpu, ram, temp) {
            eprintln!("typhon-sysmond: write error: {}", e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_proc_stat_and_calc() {
        let s1 = "cpu  100 0 50 850 0 0 0 0 0 0\ncpu0 50 0 25 425 0 0 0 0 0 0\n";
        let s2 = "cpu  150 0 75 875 0 0 0 0 0 0\ncpu0 75 0 37 437 0 0 0 0 0 0\n";
        let t1 = parse_proc_stat(s1).unwrap();
        let t2 = parse_proc_stat(s2).unwrap();
        assert_eq!(t1, CpuTimes { total: 1000, idle: 850 });
        assert_eq!(t2, CpuTimes { total: 1100, idle: 875 });
        // active diff = (1100-1000) - (875-850) = 100 - 25 = 75%
        assert_eq!(calc_cpu_percent(t1, t2), 75);
    }

    #[test]
    fn neither_a_link_nor_a_directory_stops_it() {
        let dir = env::temp_dir().join(format!("sysmond-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (victim, out) = (dir.join("victim"), dir.join("out.json"));
        fs::write(&victim, "safe").unwrap();
        std::os::unix::fs::symlink(&victim, &out).unwrap();
        write_new(&out, b"one").unwrap();
        assert_eq!(fs::read_to_string(&victim).unwrap(), "safe");
        assert_eq!(fs::read_to_string(&out).unwrap(), "one");

        // Twice, and with the name that the first version of this moved it to: that one could be guessed too.
        fs::create_dir_all(dir.join("out.aside/full")).unwrap();
        for _ in 0..2 {
            fs::remove_file(&out).unwrap();
            fs::create_dir_all(out.join("full")).unwrap();
            write_new(&out, b"two").unwrap();
            assert_eq!(fs::read_to_string(&out).unwrap(), "two");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_parse_meminfo_percent() {
        let mem = "MemTotal:       16000000 kB\nMemFree:         2000000 kB\nMemAvailable:    8000000 kB\n";
        assert_eq!(parse_meminfo_percent(mem), Some(50));
    }
}
