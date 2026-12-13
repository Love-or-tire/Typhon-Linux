//! Removing Ubuntu's own tools. apt is simulated first; if it wants to remove anything that is
//! not on the allowed list, nothing is removed.

use std::io;
use std::process::Command;

/// What `typhon-rebrand` asks apt to remove: Ubuntu's telemetry, crash, upgrade, pro and snap tools.
pub const REMOVE: &[&str] = &[
    "apport",
    "apport-gtk",
    "apport-core-dump-handler",
    "whoopsie",
    "ubuntu-report",
    "ubuntu-insights",
    "snapd",
    "ubuntu-pro-client",
    "ubuntu-advantage-desktop-daemon",
    "ubuntu-release-upgrader-core",
    "ubuntu-release-upgrader-gtk",
    "update-manager",
    "update-notifier",
    "ubuntu-drivers-common",
];

/// Packages that may go along with them: meta packages and their user interface parts. Login,
/// boot, network, GNOME and apt's keys are not here, so they can never be removed.
const ALSO: &[&str] = &[
    "ubuntu-desktop",
    "ubuntu-desktop-minimal",
    "ubuntu-minimal",
    "ubuntu-pro-client-l10n",
    "update-manager-core",
    "update-notifier-common",
    "ttf-mscorefonts-installer",
];

const META: &[&str] = &["ubuntu-desktop", "ubuntu-desktop-minimal", "ubuntu-minimal"];

/// Package names apt would remove, from the output of `apt-get -s`.
pub fn removals(simulation: &str) -> Vec<String> {
    simulation
        .lines()
        .filter_map(|l| l.strip_prefix("Remv "))
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

pub fn unexpected(removals: &[String]) -> Vec<&String> {
    removals
        .iter()
        .filter(|p| !REMOVE.contains(&p.as_str()) && !ALSO.contains(&p.as_str()))
        .collect()
}

pub fn output(program: &str, args: &[&str]) -> io::Result<String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .output()?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(io::Error::other(format!(
            "{program} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

pub fn installed(name: &str) -> bool {
    output("dpkg-query", &["-W", "-f=${db:Status-Status}", name]).is_ok_and(|s| s == "installed")
}

/// Marks what the meta packages pull in as wanted, so a later `autoremove` keeps the desktop.
pub fn keep_dependencies() -> io::Result<()> {
    for meta in META.iter().filter(|m| installed(m)) {
        let depends = output("dpkg-query", &["-W", "-f=${Depends}, ${Recommends}", meta])?;
        for name in dependency_names(&depends) {
            if !REMOVE.contains(&name) && !ALSO.contains(&name) && installed(name) {
                output("apt-mark", &["manual", name])?;
            }
        }
    }
    Ok(())
}

/// First alternative of every dependency, without version or architecture.
pub fn dependency_names(field: &str) -> impl Iterator<Item = &str> {
    field.split(',').filter_map(|d| {
        let first = d.split('|').next()?.split_whitespace().next()?;
        first.split(':').next()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_removals_outside_the_list() {
        let found = removals("Inst x\nRemv snapd [1]\nRemv gdm3 [2]\nRemv ubuntu-minimal [3]\n");
        assert_eq!(unexpected(&found), ["gdm3"]);
        for vital in [
            "gdm3",
            "ubuntu-session",
            "ubuntu-keyring",
            "apt",
            "gnome-shell",
            "network-manager",
            "systemd",
        ] {
            assert!(
                !REMOVE.contains(&vital) && !ALSO.contains(&vital),
                "{vital}"
            );
        }
    }

    #[test]
    fn reads_dependency_fields() {
        let names: Vec<_> = dependency_names("a (>= 1), b:any | c, d").collect();
        assert_eq!(names, ["a", "b", "d"]);
    }
}
