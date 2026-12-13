//! The repairs TyHelp may run as root: a closed list of fixed commands, no shell, no caller input.

/// One command line: program and arguments.
pub type Step = &'static [&'static str];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repair {
    Packages,
    Network,
    Cleanup,
}

impl Repair {
    pub const ALL: [Repair; 3] = [Repair::Packages, Repair::Network, Repair::Cleanup];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Repair::Packages => "packages",
            Repair::Network => "network",
            Repair::Cleanup => "cleanup",
        }
    }

    /// polkit action that guards this repair; see data/io.typhon.help.policy.
    pub fn action_id(self) -> &'static str {
        match self {
            Repair::Packages => "io.typhon.help.repair.packages",
            Repair::Network => "io.typhon.help.repair.network",
            Repair::Cleanup => "io.typhon.help.repair.cleanup",
        }
    }

    pub fn steps(self) -> &'static [Step] {
        match self {
            // No autoremove: a repair must not uninstall things the user did not ask about.
            Repair::Packages => &[
                &["dpkg", "--configure", "-a"],
                &["apt-get", "install", "-f", "-y"],
            ],
            Repair::Network => &[
                &["systemctl", "restart", "systemd-resolved", "NetworkManager"],
                &["resolvectl", "flush-caches"],
            ],
            Repair::Cleanup => &[&["apt-get", "clean"], &["journalctl", "--vacuum-time=5d"]],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_names_parse() {
        for repair in Repair::ALL {
            assert_eq!(Repair::parse(repair.name()), Some(repair));
        }
        assert_eq!(Repair::parse("full-auto; reboot"), None);
    }

    #[test]
    fn no_step_goes_through_a_shell() {
        for step in Repair::ALL.iter().flat_map(|r| r.steps()) {
            assert!(!["sh", "bash"].contains(&step[0]), "{step:?}");
        }
    }

    #[test]
    fn every_action_is_declared_in_the_policy() {
        let policy = include_str!("../data/io.typhon.help.policy");
        for repair in Repair::ALL {
            assert!(policy.contains(&format!("<action id=\"{}\">", repair.action_id())));
        }
    }
}
