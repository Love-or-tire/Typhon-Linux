//! `typhon-powerd --measure [seconds]`: the battery's own reading of the power drawn.

use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

fn read(dir: &Path, name: &str) -> Option<String> {
    Some(fs::read_to_string(dir.join(name)).ok()?.trim().to_string())
}

/// Microamps times microvolts, in watts.
fn watts(microamps: f64, microvolts: f64) -> f64 {
    microamps.abs() * microvolts / 1e12
}

/// Fuel gauges report either power directly or current and voltage.
fn sample(dir: &Path) -> Option<f64> {
    let number = |name| read(dir, name)?.parse::<f64>().ok();
    match number("power_now") {
        Some(uw) => Some(uw.abs() / 1e6),
        None => Some(watts(number("current_now")?, number("voltage_now")?)),
    }
}

pub fn run(seconds: u64) -> Result<(), Box<dyn std::error::Error>> {
    let dir = Path::new("/sys/class/power_supply/BAT0");
    let mut samples = Vec::new();
    for _ in 0..(seconds / 2).max(1) {
        if read(dir, "status").as_deref() != Some("Discharging") {
            return Err("pin không xả: rút sạc, đợi 1 phút rồi chạy lại".into());
        }
        samples.push(sample(dir).ok_or("không đọc được công suất từ BAT0")?);
        sleep(Duration::from_secs(2));
    }
    let average = samples.iter().sum::<f64>() / samples.len() as f64;
    println!("trung bình {average:.2} W ({} mẫu)", samples.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn microunits_give_watts() {
        assert_eq!(super::watts(-500_000.0, 16_000_000.0), 8.0);
    }
}
