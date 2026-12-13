//! `typhon-updated check` asks whether a newer Typhon is out; `verify` checks a manifest and a
//! download that are already here. Nothing is believed without a good signature, and nothing
//! is installed: package updates are `typhon update`.

mod verify;

use anyhow::{bail, ensure, Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/Love-or-tire/Typhon-Linux/main/manifest.json";
/// A key the machine's owner puts here replaces the shipped ones.
const OWNER_KEY: &str = "/etc/typhon/release-key.gpg";
/// Public keys and pinned fingerprints from the package.
const SHIPPED_KEYS: &str = "/usr/share/typhon/release-keys";

const USAGE: &str = "usage:
  typhon-updated check [--url <manifest url>] [--key <public key>]
  typhon-updated verify <manifest.json> [--file <download>] [--key <public key>]
The signature is expected next to the manifest, as <manifest>.asc";

fn trust(named: Option<PathBuf>) -> Result<verify::Trust> {
    let owner = Path::new(OWNER_KEY);
    match named {
        Some(key) => Ok(verify::Trust::key(key)),
        None if owner.exists() => Ok(verify::Trust::key(owner.to_path_buf())),
        None => verify::Trust::directory(Path::new(SHIPPED_KEYS)),
    }
}

fn download(url: &str, to: &Path) -> Result<()> {
    let status = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
        ])
        .args(["--max-filesize", "1048576", "--max-time", "30", "--output"])
        .arg(to)
        .arg("--")
        .arg(url)
        .status()
        .context("cannot run curl")?;
    ensure!(status.success(), "cannot download {url}");
    Ok(())
}

fn installed_version() -> Option<String> {
    let text = std::fs::read_to_string("/etc/os-release").ok()?;
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix('='))
            .map(|v| v.trim_matches('"').to_owned())
    };
    (field("ID")? == "typhon").then(|| field("VERSION_ID"))?
}

fn report(manifest: &verify::Manifest) -> Result<()> {
    println!("Chữ ký đúng. Kênh {}.", manifest.channel);
    if !manifest.published {
        println!("Bản {} chưa được phát hành.", manifest.latest_version);
        return Ok(());
    }
    let latest = verify::version(&manifest.latest_version)?;
    match installed_version() {
        Some(here) if verify::version(&here)? >= latest => {
            println!("Máy đang ở bản {here}, đã mới nhất.");
        }
        here => {
            println!(
                "Có bản {} (máy đang ở {}).",
                manifest.latest_version,
                here.as_deref().unwrap_or("không rõ")
            );
            if let Some(iso) = &manifest.iso {
                println!("Tệp: {} ({} byte)", iso.file, iso.size_bytes);
            }
            if !manifest.notes.is_empty() {
                println!("{}", manifest.notes);
            }
        }
    }
    Ok(())
}

fn run(args: &[String]) -> Result<()> {
    let (command, rest) = args.split_first().context(USAGE)?;
    let (mut url, mut key, mut file, mut manifest) = (MANIFEST_URL.to_owned(), None, None, None);
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().cloned().context(USAGE);
        match arg.as_str() {
            "--url" if command == "check" => url = value()?,
            "--key" => key = Some(PathBuf::from(value()?)),
            "--file" if command == "verify" => file = Some(PathBuf::from(value()?)),
            path if command == "verify" && manifest.is_none() && !path.starts_with('-') => {
                manifest = Some(PathBuf::from(path));
            }
            _ => bail!(USAGE),
        }
    }
    let trust = trust(key)?;
    match command.as_str() {
        "check" => {
            let scratch = verify::Scratch::new()?;
            let data = scratch.0.join("manifest.json");
            let signature = scratch.0.join("manifest.json.asc");
            download(&url, &data)?;
            download(&format!("{url}.asc"), &signature)
                .context("the manifest has no signature, so it is not believed")?;
            report(&verify::manifest(
                &std::fs::read(data)?,
                &signature,
                &trust,
            )?)
        }
        "verify" => {
            let path = manifest.context(USAGE)?;
            let mut signature = path.clone().into_os_string();
            signature.push(".asc");
            let found = verify::manifest(&std::fs::read(&path)?, Path::new(&signature), &trust)?;
            if let Some(file) = file {
                let wanted = found.iso.as_ref().context("the manifest names no file")?;
                verify::artifact(&file, wanted)?;
                println!("{} khớp manifest đã ký.", file.display());
            }
            report(&found)
        }
        _ => bail!(USAGE),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("typhon-updated: {e:#}");
            ExitCode::FAILURE
        }
    }
}
