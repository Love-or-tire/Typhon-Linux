use std::env;
use std::process::{self, Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime};

const DEFAULT_DELAY_MS: u64 = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Config {
    dry_run: bool,
    no_dpms: bool,
    delay_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            dry_run: false,
            no_dpms: false,
            delay_ms: DEFAULT_DELAY_MS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Help,
    Run(Config),
}

fn help_text() -> &'static str {
    concat!(
        "typhon-lock - Lock the session and put the display to sleep\n\n",
        "USAGE:\n",
        "    typhon-lock [OPTIONS]\n\n",
        "OPTIONS:\n",
        "    --delay <ms>    Delay in milliseconds before setting PowerSaveMode (default: 1000)\n",
        "    --no-dpms       Lock the session without setting display PowerSaveMode\n",
        "    --dry-run       Print planned actions without executing commands or sleeping\n",
        "    -h, --help      Show this help message\n",
    )
}

fn parse_args<I>(args: I) -> Result<Action, String>
where
    I: IntoIterator<Item = String>,
{
    let mut cfg = Config::default();
    let mut iter = args.into_iter();
    // Skip argv[0]
    let _ = iter.next();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Action::Help),
            "--dry-run" => cfg.dry_run = true,
            "--no-dpms" => cfg.no_dpms = true,
            "--delay" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "Missing value for --delay <ms>".to_string())?;
                cfg.delay_ms = parse_delay_ms(&val)?;
            }
            _ if arg.starts_with("--delay=") => {
                let val = &arg["--delay=".len()..];
                cfg.delay_ms = parse_delay_ms(val)?;
            }
            _ if arg.starts_with('-') => {
                return Err(format!("Unknown option: {}", arg));
            }
            _ => {
                return Err(format!("Unexpected argument: {}", arg));
            }
        }
    }

    Ok(Action::Run(cfg))
}

fn parse_delay_ms(raw: &str) -> Result<u64, String> {
    if raw.is_empty() {
        return Err("Empty value for --delay <ms>".to_string());
    }
    raw.parse::<u64>()
        .map_err(|_| format!("Invalid --delay value '{}': expected non-negative integer ms", raw))
}

fn run_quiet(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn execute(cfg: &Config) {
    let lock_primary = ("loginctl", &["lock-session"][..]);
    let lock_fallback = (
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.gnome.ScreenSaver",
            "--object-path",
            "/org/gnome/ScreenSaver",
            "--method",
            "org.gnome.ScreenSaver.Lock",
        ][..],
    );
    let dpms_cmd = (
        "busctl",
        &[
            "--user",
            "set-property",
            "org.gnome.Mutter.DisplayConfig",
            "/org/gnome/Mutter/DisplayConfig",
            "org.gnome.Mutter.DisplayConfig",
            "PowerSaveMode",
            "i",
            "1",
        ][..],
    );

    if cfg.dry_run {
        println!("[dry-run] {} {}", lock_primary.0, lock_primary.1.join(" "));
        println!(
            "[dry-run] fallback: {} {}",
            lock_fallback.0,
            lock_fallback.1.join(" ")
        );
        if cfg.no_dpms {
            println!("[dry-run] --no-dpms enabled: skipping sleep and PowerSaveMode");
        } else {
            println!("[dry-run] sleep {} ms", cfg.delay_ms);
            println!("[dry-run] {} {}", dpms_cmd.0, dpms_cmd.1.join(" "));
        }
        return;
    }

    if !run_quiet(lock_primary.0, lock_primary.1) {
        let _ = run_quiet(lock_fallback.0, lock_fallback.1);
    }

    if !cfg.no_dpms {
        if cfg.delay_ms > 0 {
            // Closing the lid now freezes this process, and it carries on when the lid opens: turning
            // the screen off then would leave it black in front of the user.
            let (delay, before) = (Duration::from_millis(cfg.delay_ms), SystemTime::now());
            thread::sleep(delay);
            if slept_through(before.elapsed().ok(), delay) {
                return;
            }
        }
        let _ = run_quiet(dpms_cmd.0, dpms_cmd.1);
    }
}

/// True when much more time went by than was asked for, or the clock went back.
fn slept_through(elapsed: Option<Duration>, delay: Duration) -> bool {
    elapsed.is_none_or(|e| e > delay + Duration::from_secs(1))
}

fn main() {
    match parse_args(env::args()) {
        Ok(Action::Help) => {
            print!("{}", help_text());
        }
        Ok(Action::Run(cfg)) => {
            execute(&cfg);
        }
        Err(err) => {
            eprintln!("typhon-lock: {}", err);
            eprintln!("Try 'typhon-lock --help' for usage.");
            process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn default_config() {
        let res = parse_args(args(&["typhon-lock"])).expect("parse default");
        assert_eq!(
            res,
            Action::Run(Config {
                dry_run: false,
                no_dpms: false,
                delay_ms: 1000,
            })
        );
    }

    #[test]
    fn help_flags() {
        assert_eq!(parse_args(args(&["typhon-lock", "--help"])), Ok(Action::Help));
        assert_eq!(parse_args(args(&["typhon-lock", "-h"])), Ok(Action::Help));
        assert_eq!(
            parse_args(args(&["typhon-lock", "--dry-run", "--help"])),
            Ok(Action::Help)
        );
    }

    #[test]
    fn valid_options_and_combinations() {
        let res = parse_args(args(&[
            "typhon-lock",
            "--dry-run",
            "--no-dpms",
            "--delay",
            "250",
        ]))
        .expect("parse combined");
        assert_eq!(
            res,
            Action::Run(Config {
                dry_run: true,
                no_dpms: true,
                delay_ms: 250,
            })
        );

        let res_eq = parse_args(args(&["typhon-lock", "--delay=0"])).expect("parse delay=0");
        assert_eq!(
            res_eq,
            Action::Run(Config {
                dry_run: false,
                no_dpms: false,
                delay_ms: 0,
            })
        );
    }

    #[test]
    fn invalid_options_rejected() {
        assert!(parse_args(args(&["typhon-lock", "--delay"])).is_err());
        assert!(parse_args(args(&["typhon-lock", "--delay="])).is_err());
        assert!(parse_args(args(&["typhon-lock", "--delay", "abc"])).is_err());
        assert!(parse_args(args(&["typhon-lock", "--delay", "-10"])).is_err());
        assert!(parse_args(args(&["typhon-lock", "--bogus"])).is_err());
        assert!(parse_args(args(&["typhon-lock", "extra"])).is_err());
    }

    #[test]
    fn a_suspend_during_the_delay_is_noticed() {
        let delay = Duration::from_secs(1);
        assert!(!slept_through(Some(Duration::from_millis(1050)), delay));
        assert!(slept_through(Some(Duration::from_secs(900)), delay));
        assert!(slept_through(None, delay));
    }
}
