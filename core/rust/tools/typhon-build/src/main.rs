//! typhon-build: keeps the inputs of the Typhon ISO pinned and checks that two builds contain the
//! same packages (docs/M2-DESIGN.md, B1). The ISO itself is built by
//! core/build/scripts/typhon-build.sh, which reads the same lock files.

mod archive;
mod assets;
mod debver;
mod lock;
mod manifest;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};

use crate::lock::Lock;

#[derive(Parser)]
#[command(name = "typhon-build", version, about)]
struct Cli {
    /// Root of the repository; found from the current directory when missing
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Pinned versions: Debian snapshot, Rust toolchain, CI images
    #[command(subcommand)]
    Lock(LockCommand),
    /// Logo, wallpaper and Plymouth theme, pinned by SHA-256 in core/build/assets.sha256
    #[command(subcommand)]
    Assets(AssetsCommand),
    /// Package list of a built ISO
    #[command(subcommand)]
    Manifest(ManifestCommand),
}

#[derive(Subcommand)]
enum LockCommand {
    /// Check that every input is pinned (offline)
    Check,
    /// Move to another Debian snapshot and print the packages that change
    Update {
        /// Snapshot such as 20261212T000000Z; today at 00:00 UTC when missing
        #[arg(long)]
        snapshot: Option<String>,
        /// Report only packages named in this manifest or package list
        #[arg(long, value_name = "FILE")]
        only: Option<PathBuf>,
        /// Print the changes without writing build.lock
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum AssetsCommand {
    /// Compare the files on disk with assets.sha256
    Verify,
    /// Download the missing files from the release named in build.lock
    Fetch,
    /// Rewrite assets.sha256 from the files on disk
    Lock,
    /// Copy the files to DIR under the names the release uses
    Export { dir: PathBuf },
}

#[derive(Subcommand)]
enum ManifestCommand {
    /// Compare two manifests; exit status 1 when they differ
    Diff { old: PathBuf, new: PathBuf },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        // 2 keeps "could not compare" apart from "compared and different".
        Err(error) => {
            eprintln!("typhon-build: {error:#}");
            ExitCode::from(2)
        }
    }
}

/// Runs one command. `Ok(false)` means the check ran and did not pass.
fn run(cli: Cli) -> Result<bool> {
    let root = match cli.root {
        Some(root) => root,
        None => find_root(&std::env::current_dir()?)?,
    };
    let build_dir = root.join("core/build");
    let lock_path = build_dir.join("build.lock");
    let lock = Lock::load(&lock_path)?;

    match cli.command {
        Command::Lock(LockCommand::Check) => {
            let problems = lock::check_repo(&root)?;
            for problem in &problems {
                eprintln!("FAIL: {problem}");
            }
            if problems.is_empty() {
                println!("OK: {} at {}", lock.suite, lock.snapshot);
            }
            Ok(problems.is_empty())
        }
        Command::Lock(LockCommand::Update {
            snapshot,
            only,
            dry_run,
        }) => {
            let snapshot = match snapshot {
                Some(snapshot) => snapshot,
                None => archive::today()?,
            };
            lock::validate_snapshot(&snapshot)?;
            let only = only.as_deref().map(archive::read_names).transpose()?;
            let before = archive::candidates(&lock.suite, &lock.snapshot)?;
            let after = archive::candidates(&lock.suite, &snapshot)?;
            let changes = archive::changes(&before, &after, only.as_ref());
            for change in &changes {
                println!("{change}");
            }
            println!(
                "{} -> {snapshot}: {} packages change",
                lock.snapshot,
                changes.len()
            );
            if !dry_run {
                lock::write_snapshot(&lock_path, &snapshot)?;
                println!("wrote {}", lock_path.display());
            }
            Ok(true)
        }
        Command::Assets(command) => {
            let list = build_dir.join(assets::LIST);
            match command {
                AssetsCommand::Verify => {
                    let problems = assets::verify(&build_dir, &assets::load(&list)?)?;
                    for problem in &problems {
                        eprintln!("FAIL: {problem}");
                    }
                    Ok(problems.is_empty())
                }
                AssetsCommand::Fetch => {
                    let base_url = lock.assets.base_url.as_deref().context(
                        "build.lock has no assets.base_url: the assets release is not published",
                    )?;
                    assets::fetch(&build_dir, &assets::load(&list)?, base_url)?;
                    Ok(true)
                }
                AssetsCommand::Lock => {
                    let count = assets::write_list(&build_dir, &list)?;
                    println!("wrote {} ({count} files)", list.display());
                    Ok(true)
                }
                AssetsCommand::Export { dir } => {
                    let entries = assets::load(&list)?;
                    let problems = assets::verify(&build_dir, &entries)?;
                    if !problems.is_empty() {
                        bail!("{}", problems.join("\n"));
                    }
                    assets::export(&build_dir, &entries, &dir)?;
                    println!("{} files in {}", entries.len(), dir.display());
                    Ok(true)
                }
            }
        }
        Command::Manifest(ManifestCommand::Diff { old, new }) => {
            let diff = manifest::diff(
                &manifest::load(&old)?,
                &manifest::load(&new)?,
                &lock.manifest.floating,
            );
            print!("{diff}");
            Ok(diff.is_same())
        }
    }
}

/// Walks up from `start` to the directory that has core/build/build.lock.
fn find_root(start: &Path) -> Result<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join("core/build/build.lock").is_file())
        .map(Path::to_path_buf)
        .context("core/build/build.lock not found here or above; pass --root")
}
