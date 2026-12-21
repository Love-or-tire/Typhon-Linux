use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};

const ISO_URL: &str = "https://typhon-linux.typhon-linux-1.workers.dev/iso";
const MANIFEST_URL: &str = "https://typhon-linux.typhon-linux-1.workers.dev/manifest.json";
const EXPECTED_SHA256: &str = "4295b25159bea5e008478ece7f6303c79ff1ba75093af6a928dd62faa8f8bc30";
const DEFAULT_ISO_PATH: &str = "/tmp/typhon-linux.iso";

#[derive(Debug, Clone, PartialEq, Eq)]
struct UsbDrive {
    name: String,
    size: String,
    model: String,
}

fn parse_lsblk_usb(output: &str) -> Vec<UsbDrive> {
    let mut drives = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Expected format from: lsblk -d -n -P -o NAME,SIZE,MODEL,RM,TRAN
        let name = extract_kv(trimmed, "NAME").unwrap_or_default();
        let size = extract_kv(trimmed, "SIZE").unwrap_or_default();
        let model = extract_kv(trimmed, "MODEL").unwrap_or_else(|| "USB Drive".to_string());
        let rm = extract_kv(trimmed, "RM").unwrap_or_default();
        let tran = extract_kv(trimmed, "TRAN").unwrap_or_default();

        if !name.is_empty() && (rm == "1" || tran.eq_ignore_ascii_case("usb")) {
            drives.push(UsbDrive { name, size, model });
        }
    }
    drives
}

fn extract_kv(line: &str, key: &str) -> Option<String> {
    let prefix = format!("{}=\"", key);
    let start = line.find(&prefix)? + prefix.len();
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(rest[..end].trim().to_string())
}

fn parse_sha256_output(output: &str) -> Option<String> {
    output
        .split_whitespace()
        .next()
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()))
}

fn extract_manifest_sha256(json: &str) -> Option<String> {
    // Lightweight JSON field extraction for "sha256": "..."
    let key = "\"sha256\"";
    let idx = json.find(key)?;
    let rest = &json[idx + key.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    let after_quote = after_colon.strip_prefix('"')?;
    let end_quote = after_quote.find('"')?;
    let hash = after_quote[..end_quote].trim().to_ascii_lowercase();
    if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(hash)
    } else {
        None
    }
}

fn check_manifest() -> String {
    println!("Checking manifest at {} ...", MANIFEST_URL);
    if let Ok(out) = Command::new("curl")
        .args(["-fsSL", "--max-time", "10", MANIFEST_URL])
        .output()
    {
        if out.status.success() {
            let body = String::from_utf8_lossy(&out.stdout);
            if let Some(hash) = extract_manifest_sha256(&body) {
                println!("Manifest SHA-256: {}", hash);
                return hash;
            }
        }
    }
    println!(
        "Using built-in expected SHA-256: {}",
        EXPECTED_SHA256
    );
    EXPECTED_SHA256.to_string()
}

fn download_iso(dest: &str) -> io::Result<()> {
    println!("Downloading Typhon Linux ISO from {} ...", ISO_URL);
    let status = Command::new("curl")
        .args(["-fL", "-C", "-", "--progress-bar", "-o", dest, ISO_URL])
        .status()?;
    if !status.success() {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            "curl download failed",
        ));
    }
    Ok(())
}

fn verify_sha256(path: &str, expected: &str) -> io::Result<bool> {
    println!("Verifying SHA-256 of {} ...", path);
    let out = Command::new("sha256sum").arg(path).output()?;
    if !out.status.success() {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            "sha256sum command failed",
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    match parse_sha256_output(&stdout) {
        Some(actual) => {
            println!("Actual:   {}", actual);
            println!("Expected: {}", expected);
            Ok(actual == expected)
        }
        None => Ok(false),
    }
}

fn list_usb_drives() -> io::Result<Vec<UsbDrive>> {
    let out = Command::new("lsblk")
        .args(["-d", "-n", "-P", "-o", "NAME,SIZE,MODEL,RM,TRAN"])
        .output()?;
    if !out.status.success() {
        return Err(io::Error::new(io::ErrorKind::Other, "lsblk failed"));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    Ok(parse_lsblk_usb(&stdout))
}

fn flash_drive(iso_path: &str, dev_name: &str) -> io::Result<()> {
    let dev_path = format!("/dev/{}", dev_name);
    println!("Flashing {} -> {} ...", iso_path, dev_path);
    let status = Command::new("dd")
        .args([
            &format!("if={}", iso_path),
            &format!("of={}", dev_path),
            "bs=4M",
            "status=progress",
            "oflag=sync",
        ])
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()?;
    if !status.success() {
        return Err(io::Error::new(io::ErrorKind::Other, "dd failed"));
    }
    let _ = Command::new("sync").status();
    println!("Flash complete! You can safely remove {}.", dev_path);
    Ok(())
}

fn print_help() {
    println!("typhon-flash - Official USB flasher for Typhon Linux");
    println!("Usage: typhon-flash [OPTIONS]");
    println!("Options:");
    println!("  --check-manifest    Fetch/verify remote manifest SHA-256 and exit");
    println!("  --iso <PATH>        Use or save ISO at <PATH> (default: {})", DEFAULT_ISO_PATH);
    println!("  --help, -h          Show this help message");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }

    if args.iter().any(|a| a == "--check-manifest") {
        let _ = check_manifest();
        return;
    }

    let mut iso_path = DEFAULT_ISO_PATH.to_string();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--iso" && i + 1 < args.len() {
            iso_path = args[i + 1].clone();
            i += 2;
        } else {
            i += 1;
        }
    }

    let expected_hash = check_manifest();

    if !Path::new(&iso_path).exists() {
        if let Err(e) = download_iso(&iso_path) {
            eprintln!("Download error: {}", e);
            std::process::exit(1);
        }
    }

    match verify_sha256(&iso_path, &expected_hash) {
        Ok(true) => println!("SHA-256 verified OK."),
        Ok(false) => {
            eprintln!("SHA-256 mismatch! Aborting.");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("SHA-256 verification error: {}", e);
            std::process::exit(1);
        }
    }

    let drives = match list_usb_drives() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Failed to list USB drives: {}", e);
            std::process::exit(1);
        }
    };

    if drives.is_empty() {
        eprintln!("No removable USB drives detected.");
        std::process::exit(1);
    }

    println!("\nAvailable removable USB drives:");
    for (idx, d) in drives.iter().enumerate() {
        println!("  [{}] /dev/{}  {}  ({})", idx + 1, d.name, d.size, d.model);
    }

    print!("\nSelect drive number to flash (or 'q' to quit): ");
    let _ = io::stdout().flush();
    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_err() {
        std::process::exit(1);
    }
    let choice = input.trim();
    if choice.eq_ignore_ascii_case("q") || choice.is_empty() {
        println!("Aborted.");
        return;
    }

    let idx: usize = match choice.parse::<usize>() {
        Ok(n) if n >= 1 && n <= drives.len() => n - 1,
        _ => {
            eprintln!("Invalid selection.");
            std::process::exit(1);
        }
    };

    let target = &drives[idx];
    print!(
        "WARNING: All data on /dev/{} ({}) will be erased! Type 'YES' to confirm: ",
        target.name, target.model
    );
    let _ = io::stdout().flush();
    let mut confirm = String::new();
    if io::stdin().read_line(&mut confirm).is_err() || confirm.trim() != "YES" {
        println!("Aborted.");
        return;
    }

    if let Err(e) = flash_drive(&iso_path, &target.name) {
        eprintln!("Flash failed: {}", e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_lsblk_usb() {
        let sample = r#"
NAME="sda" SIZE="476.9G" MODEL="Samsung SSD" RM="0" TRAN="nvme"
NAME="sdb" SIZE="29.8G" MODEL="SanDisk Ultra" RM="1" TRAN="usb"
NAME="sdc" SIZE="14.9G" MODEL="Kingston DataTraveler" RM="1" TRAN=""
"#;
        let drives = parse_lsblk_usb(sample);
        assert_eq!(drives.len(), 2);
        assert_eq!(drives[0].name, "sdb");
        assert_eq!(drives[0].model, "SanDisk Ultra");
        assert_eq!(drives[1].name, "sdc");
    }

    #[test]
    fn test_parse_sha256_output() {
        let line = "e8dbccb2e1d551248da6d321e0768c7671181885990315c9ce70fca29f01114e  /tmp/typhon.iso\n";
        assert_eq!(
            parse_sha256_output(line).as_deref(),
            Some(EXPECTED_SHA256)
        );
    }

    #[test]
    fn test_extract_manifest_sha256() {
        let json = r#"{"version":"1.0","sha256":"E8DBCCB2E1D551248DA6D321E0768C7671181885990315C9CE70FCA29F01114E"}"#;
        assert_eq!(
            extract_manifest_sha256(json).as_deref(),
            Some(EXPECTED_SHA256)
        );
    }
}
