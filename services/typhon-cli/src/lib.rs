//! Parsing for the `typhon` CLI (see docs/RUST-PLAN.md, item P2).
//!
//! The CLI only builds requests. Execution goes through D-Bus to the system
//! services, which check polkit per action. Package names are validated here
//! before they reach any backend (SEC4 in the plan): a name that begins with
//! `-` would be read as an option by apt or flatpak.

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Install { package: String },
    Remove { package: String },
    Search { query: String },
    Run { package: String, args: Vec<String> },
    Update,
    Doctor,
    Fix { action: String },
    Info,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    NoCommand,
    UnknownCommand(String),
    MissingArgument(&'static str),
    InvalidPackageName(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::NoCommand => write!(
                f,
                "usage: typhon <install|remove|search|run|update|doctor|fix|info> ..."
            ),
            ParseError::UnknownCommand(c) => write!(f, "unknown command: {c}"),
            ParseError::MissingArgument(what) => write!(f, "missing argument: {what}"),
            ParseError::InvalidPackageName(n) => write!(f, "invalid package name: {n:?}"),
        }
    }
}

/// Debian package name rule: lowercase letters, digits, `+`, `-`, `.`;
/// at least 2 characters; must start with a letter or digit.
pub fn validate_package_name(name: &str) -> Result<&str, ParseError> {
    let bytes = name.as_bytes();
    let ok_chars = bytes
        .iter()
        .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.'));
    let starts_ok = bytes
        .first()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    if bytes.len() >= 2 && ok_chars && starts_ok {
        Ok(name)
    } else {
        Err(ParseError::InvalidPackageName(name.to_string()))
    }
}

/// Parse argv without the program name, e.g. `["install", "htop"]`.
pub fn parse(args: &[String]) -> Result<Command, ParseError> {
    let mut it = args.iter();
    let cmd = it.next().ok_or(ParseError::NoCommand)?;
    match cmd.as_str() {
        "install" => Ok(Command::Install {
            package: pkg(it.next())?,
        }),
        "remove" => Ok(Command::Remove {
            package: pkg(it.next())?,
        }),
        "search" => {
            let query: Vec<&String> = it.collect();
            if query.is_empty() {
                return Err(ParseError::MissingArgument("query"));
            }
            Ok(Command::Search {
                query: query
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            })
        }
        "run" => {
            let package = pkg(it.next())?;
            Ok(Command::Run {
                package,
                args: it.cloned().collect(),
            })
        }
        "update" => Ok(Command::Update),
        "doctor" => Ok(Command::Doctor),
        "fix" => match it.next() {
            Some(a) => Ok(Command::Fix { action: a.clone() }),
            None => Err(ParseError::MissingArgument("action")),
        },
        "info" => Ok(Command::Info),
        other => Err(ParseError::UnknownCommand(other.to_string())),
    }
}

fn pkg(arg: Option<&String>) -> Result<String, ParseError> {
    let a = arg.ok_or(ParseError::MissingArgument("package"))?;
    validate_package_name(a).map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_install_and_remove() {
        assert_eq!(
            parse(&v(&["install", "htop"])),
            Ok(Command::Install {
                package: "htop".into()
            })
        );
        assert_eq!(
            parse(&v(&["remove", "g++-13"])),
            Ok(Command::Remove {
                package: "g++-13".into()
            })
        );
    }

    #[test]
    fn rejects_option_like_names() {
        assert!(matches!(
            parse(&v(&["install", "--purge"])),
            Err(ParseError::InvalidPackageName(_))
        ));
        assert!(matches!(
            parse(&v(&["install", "-y"])),
            Err(ParseError::InvalidPackageName(_))
        ));
        assert!(matches!(
            parse(&v(&["install", "Htop"])),
            Err(ParseError::InvalidPackageName(_))
        ));
        assert!(matches!(
            parse(&v(&["install", "a"])),
            Err(ParseError::InvalidPackageName(_))
        ));
    }

    #[test]
    fn search_joins_words() {
        assert_eq!(
            parse(&v(&["search", "video", "editor"])),
            Ok(Command::Search {
                query: "video editor".into()
            })
        );
        assert_eq!(
            parse(&v(&["search"])),
            Err(ParseError::MissingArgument("query"))
        );
    }

    #[test]
    fn run_keeps_trailing_args() {
        assert_eq!(
            parse(&v(&["run", "firefox", "--new-window", "x"])),
            Ok(Command::Run {
                package: "firefox".into(),
                args: v(&["--new-window", "x"])
            })
        );
    }

    #[test]
    fn simple_commands_and_errors() {
        assert_eq!(parse(&v(&["update"])), Ok(Command::Update));
        assert_eq!(parse(&v(&["doctor"])), Ok(Command::Doctor));
        assert_eq!(parse(&v(&["info"])), Ok(Command::Info));
        assert_eq!(
            parse(&v(&["fix", "network"])),
            Ok(Command::Fix {
                action: "network".into()
            })
        );
        assert_eq!(
            parse(&v(&["fix"])),
            Err(ParseError::MissingArgument("action"))
        );
        assert_eq!(parse(&[]), Err(ParseError::NoCommand));
        assert_eq!(
            parse(&v(&["nope"])),
            Err(ParseError::UnknownCommand("nope".into()))
        );
    }
}

/// A D-Bus method call the CLI will make. The transport (zbus) is added in a
/// later step; this mapping is pure so it can be tested without a bus.
#[derive(Debug, PartialEq, Eq)]
pub struct DbusCall {
    pub destination: &'static str,
    pub path: &'static str,
    pub interface: &'static str,
    pub method: &'static str,
    pub args: Vec<String>,
}

/// Map a parsed command to the system service method that handles it.
/// Interface names follow docs/RUST-PLAN.md (io.typhon.*1).
pub fn to_dbus(cmd: &Command) -> DbusCall {
    fn call(
        destination: &'static str,
        path: &'static str,
        interface: &'static str,
        method: &'static str,
        args: Vec<String>,
    ) -> DbusCall {
        DbusCall {
            destination,
            path,
            interface,
            method,
            args,
        }
    }
    match cmd {
        Command::Install { package } => call(
            "io.typhon.Packages1",
            "/io/typhon/Packages1",
            "io.typhon.Packages1",
            "Install",
            vec![package.clone()],
        ),
        Command::Remove { package } => call(
            "io.typhon.Packages1",
            "/io/typhon/Packages1",
            "io.typhon.Packages1",
            "Remove",
            vec![package.clone()],
        ),
        Command::Search { query } => call(
            "io.typhon.Packages1",
            "/io/typhon/Packages1",
            "io.typhon.Packages1",
            "Search",
            vec![query.clone()],
        ),
        Command::Run { package, args } => {
            let mut a = vec![package.clone()];
            a.extend(args.iter().cloned());
            call(
                "io.typhon.Packages1",
                "/io/typhon/Packages1",
                "io.typhon.Packages1",
                "Run",
                a,
            )
        }
        Command::Update => call(
            "io.typhon.Update1",
            "/io/typhon/Update1",
            "io.typhon.Update1",
            "Check",
            vec![],
        ),
        Command::Doctor => call(
            "io.typhon.Help1",
            "/io/typhon/Help1",
            "io.typhon.Help1",
            "Diagnose",
            vec![],
        ),
        Command::Fix { action } => call(
            "io.typhon.Help1",
            "/io/typhon/Help1",
            "io.typhon.Help1",
            "Fix",
            vec![action.clone()],
        ),
        Command::Info => call(
            "io.typhon.Help1",
            "/io/typhon/Help1",
            "io.typhon.Help1",
            "Info",
            vec![],
        ),
    }
}

#[cfg(test)]
mod dbus_tests {
    use super::*;

    #[test]
    fn install_maps_to_packages_service() {
        let c = to_dbus(&Command::Install {
            package: "htop".into(),
        });
        assert_eq!(c.destination, "io.typhon.Packages1");
        assert_eq!(c.method, "Install");
        assert_eq!(c.args, vec!["htop".to_string()]);
    }

    #[test]
    fn run_passes_package_then_args() {
        let c = to_dbus(&Command::Run {
            package: "firefox".into(),
            args: vec!["--new-window".into()],
        });
        assert_eq!(c.method, "Run");
        assert_eq!(
            c.args,
            vec!["firefox".to_string(), "--new-window".to_string()]
        );
    }

    #[test]
    fn doctor_and_fix_go_to_help_service() {
        assert_eq!(to_dbus(&Command::Doctor).destination, "io.typhon.Help1");
        let f = to_dbus(&Command::Fix {
            action: "network".into(),
        });
        assert_eq!((f.interface, f.method), ("io.typhon.Help1", "Fix"));
        assert_eq!(f.args, vec!["network".to_string()]);
    }

    #[test]
    fn every_command_has_a_path_under_its_destination() {
        let cmds = vec![
            Command::Install {
                package: "htop".into(),
            },
            Command::Remove {
                package: "htop".into(),
            },
            Command::Search { query: "x".into() },
            Command::Run {
                package: "x".into(),
                args: vec![],
            },
            Command::Update,
            Command::Doctor,
            Command::Fix { action: "a".into() },
            Command::Info,
        ];
        for c in &cmds {
            let d = to_dbus(c);
            assert!(d.path.starts_with("/io/typhon/"), "{d:?}");
            assert!(d.destination.starts_with("io.typhon."), "{d:?}");
        }
    }
}
