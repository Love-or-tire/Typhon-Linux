//! typhon-vmtest: boots a Typhon live ISO in QEMU and decides whether it is fit to ship
//! (docs/RUST-PLAN.md section 8, docs/M2-DESIGN.md T1). It drives QEMU over QMP, reads the report
//! that the live image prints on its serial port, and compares the screen with stored pictures.

mod grub;
mod needle;
mod qmp;
mod report;
mod vm;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

use crate::needle::{Picture, Region};
use crate::vm::{Boot, Vm};

#[derive(Parser)]
#[command(name = "typhon-vmtest", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Boot the ISO once per variant and write the results to DIR; exit status 1 when one fails
    Boot {
        iso: PathBuf,
        /// Screenshots, serial logs, report.json and report.md go here
        #[arg(long, value_name = "DIR", default_value = "vmtest")]
        out: PathBuf,
        /// Boots to test, in order
        #[arg(long, value_enum, value_delimiter = ',', default_values_t = [Variant::Plymouth, Variant::NoPlymouth])]
        variant: Vec<Variant>,
        /// Most seconds from kernel start to the desktop
        #[arg(long, default_value_t = 120)]
        desktop_within: u64,
        /// Seconds to wait for the whole live boot report
        #[arg(long, default_value_t = 600)]
        timeout: u64,
        /// Directory with needles.toml; the screen is not checked without it
        #[arg(long, value_name = "DIR")]
        needles: Option<PathBuf>,
    },
    /// Compare a screenshot with the needles
    Compare {
        screenshot: PathBuf,
        #[arg(long, value_name = "DIR")]
        needles: PathBuf,
    },
    /// Cut a region out of a screenshot as the picture of a needle
    Crop {
        screenshot: PathBuf,
        /// x,y,width,height
        region: Region,
        output: PathBuf,
    },
}

#[derive(Clone, Copy, PartialEq, ValueEnum, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Variant {
    /// The default GRUB entry, as a user boots it
    Plymouth,
    /// The GRUB entry that turns Plymouth off
    NoPlymouth,
}

impl Variant {
    fn name(self) -> &'static str {
        match self {
            Self::Plymouth => "plymouth",
            Self::NoPlymouth => "no-plymouth",
        }
    }
}

/// Result of one boot.
#[derive(Serialize)]
struct Outcome {
    variant: Variant,
    passed: bool,
    /// Seconds from kernel start to the desktop, as the guest measured it.
    desktop_seconds: Option<u64>,
    failures: Vec<String>,
}

struct Limits {
    desktop_within: u64,
    timeout: Duration,
}

/// After the report: services that start late still get to draw the dock and the Island.
const SETTLE: Duration = Duration::from_secs(10);
/// How long the screen may take to match the needles after that.
const NEEDLE_WAIT: Duration = Duration::from_secs(30);
const PROGRESS_SHOT: Duration = Duration::from_secs(60);

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        // 2 keeps "could not test" apart from "tested and failed".
        Err(error) => {
            eprintln!("typhon-vmtest: {error:#}");
            ExitCode::from(2)
        }
    }
}

fn run(command: Command) -> Result<bool> {
    match command {
        Command::Boot {
            iso,
            out,
            variant,
            desktop_within,
            timeout,
            needles,
        } => {
            let needles = needles.as_deref().map(needle::load).transpose()?;
            let iso = fs::canonicalize(&iso).with_context(|| format!("{}", iso.display()))?;
            fs::create_dir_all(&out)?;
            let out = fs::canonicalize(&out)?;
            let limits = Limits {
                desktop_within,
                timeout: Duration::from_secs(timeout),
            };
            let mut outcomes = Vec::new();
            for variant in variant {
                let dir = out.join(variant.name());
                println!("== {}", variant.name());
                let outcome = boot(&iso, &dir, variant, &limits, needles.as_deref())?;
                for failure in &outcome.failures {
                    println!("FAIL: {failure}");
                }
                println!("{}", summary(&outcome));
                outcomes.push(outcome);
            }
            fs::write(
                out.join("report.json"),
                serde_json::to_string_pretty(&outcomes)? + "\n",
            )?;
            fs::write(out.join("report.md"), markdown(&outcomes))?;
            Ok(outcomes.iter().all(|outcome| outcome.passed))
        }
        Command::Compare {
            screenshot,
            needles,
        } => {
            let failures = needle::check(&needle::load(&needles)?, &Picture::load(&screenshot)?);
            for failure in &failures {
                println!("FAIL: {failure}");
            }
            Ok(failures.is_empty())
        }
        Command::Crop {
            screenshot,
            region,
            output,
        } => {
            Picture::load(&screenshot)?.crop(region)?.save(&output)?;
            Ok(true)
        }
    }
}

fn boot(
    iso: &Path,
    dir: &Path,
    variant: Variant,
    limits: &Limits,
    needles: Option<&[needle::Needle]>,
) -> Result<Outcome> {
    // Pictures and logs of an earlier run must not pass for this one's.
    if dir.exists() {
        fs::remove_dir_all(dir).with_context(|| format!("clear {}", dir.display()))?;
    }
    fs::create_dir_all(dir)?;
    let boot = match variant {
        Variant::Plymouth => Boot::Menu,
        Variant::NoPlymouth => Boot::Kernel(grub::without_plymouth(iso, dir)?),
    };
    let mut vm = Vm::start(iso, dir, &boot)?;
    let started = Instant::now();
    let mut next_shot = PROGRESS_SHOT;
    let mut failures = Vec::new();

    let finished = loop {
        sleep(Duration::from_secs(1));
        if report::is_complete(&vm.serial()?) {
            break true;
        }
        if let Some(status) = vm.exited()? {
            failures.push(format!("QEMU stopped during the boot ({status})"));
            break false;
        }
        let elapsed = started.elapsed();
        if elapsed >= limits.timeout {
            failures.push(format!(
                "no complete live boot report after {} s",
                limits.timeout.as_secs()
            ));
            break false;
        }
        if elapsed >= next_shot {
            vm.screenshot(&format!("progress-{}s", next_shot.as_secs()))?;
            next_shot += PROGRESS_SHOT;
        }
    };

    let report = report::parse(&vm.serial()?);
    if finished {
        failures.extend(report.failures(limits.desktop_within));
        sleep(SETTLE);
    }
    if vm.exited()?.is_none() {
        failures.extend(check_screen(
            &mut vm,
            if finished { needles } else { None },
        )?);
    }
    vm.stop();
    Ok(Outcome {
        variant,
        passed: failures.is_empty(),
        desktop_seconds: report.desktop_seconds,
        failures,
    })
}

/// Takes screen.png, again and again until it matches or the time is up.
fn check_screen(vm: &mut Vm, needles: Option<&[needle::Needle]>) -> Result<Vec<String>> {
    let started = Instant::now();
    loop {
        let screenshot = vm.screenshot("screen")?;
        let Some(needles) = needles else {
            return Ok(Vec::new());
        };
        let failures = needle::check(needles, &Picture::load(&screenshot)?);
        if failures.is_empty() || started.elapsed() >= NEEDLE_WAIT {
            return Ok(failures);
        }
        sleep(Duration::from_secs(3));
    }
}

fn summary(outcome: &Outcome) -> String {
    let time = outcome
        .desktop_seconds
        .map_or("no desktop".to_owned(), |s| format!("desktop after {s} s"));
    let result = if outcome.passed { "PASS" } else { "FAIL" };
    format!("{result}: {}, {time}", outcome.variant.name())
}

fn markdown(outcomes: &[Outcome]) -> String {
    let mut text = String::from("| Boot | Result | Desktop after |\n|---|---|---|\n");
    for outcome in outcomes {
        let time = outcome
            .desktop_seconds
            .map_or("-".to_owned(), |s| format!("{s} s"));
        let result = if outcome.passed { "pass" } else { "**fail**" };
        let _ = writeln!(text, "| {} | {result} | {time} |", outcome.variant.name());
    }
    for outcome in outcomes.iter().filter(|outcome| !outcome.passed) {
        let _ = writeln!(text, "\n{}:\n", outcome.variant.name());
        for failure in &outcome.failures {
            let _ = writeln!(text, "- {failure}");
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_lists_failures() {
        let outcomes = [
            Outcome {
                variant: Variant::Plymouth,
                passed: true,
                desktop_seconds: Some(31),
                failures: vec![],
            },
            Outcome {
                variant: Variant::NoPlymouth,
                passed: false,
                desktop_seconds: None,
                failures: vec!["gdm is not active".to_owned()],
            },
        ];
        assert_eq!(
            markdown(&outcomes),
            "| Boot | Result | Desktop after |\n|---|---|---|\n\
             | plymouth | pass | 31 s |\n| no-plymouth | **fail** | - |\n\
             \nno-plymouth:\n\n- gdm is not active\n"
        );
    }

    #[test]
    fn command_line_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        let cli = Cli::parse_from(["typhon-vmtest", "boot", "a.iso", "--variant", "no-plymouth"]);
        assert!(
            matches!(cli.command, Command::Boot { variant, .. } if variant == [Variant::NoPlymouth])
        );
    }
}
