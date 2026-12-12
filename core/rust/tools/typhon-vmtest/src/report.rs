//! The live boot report: `TYPHON-LIVE:` lines that /usr/libexec/typhon/typhon-live-report (made by
//! core/build/scripts/typhon-build.sh) prints on the first serial port.

const PREFIX: &str = "TYPHON-LIVE: ";

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    complete: bool,
    gdm_active: bool,
    live_session: bool,
    failed_units: Vec<String>,
    /// `None` when the image has no such section: it was built before the section existed.
    failed_user_units: Option<Vec<String>>,
    pub desktop_seconds: Option<u64>,
}

/// The report ends with `done`; before that the failed units and sessions may still be missing.
pub fn is_complete(serial: &str) -> bool {
    serial
        .lines()
        .any(|line| line.trim_end().ends_with("TYPHON-LIVE: done"))
}

pub fn parse(serial: &str) -> Report {
    #[derive(PartialEq)]
    enum Section {
        Other,
        Units,
        UserUnits,
        Sessions,
    }
    let mut report = Report {
        complete: is_complete(serial),
        ..Report::default()
    };
    let mut section = Section::Other;
    for line in serial.lines().map(str::trim_end) {
        // GRUB leaves terminal codes without a line end in front of the first line.
        if let Some((_, message)) = line.split_once(PREFIX) {
            section = match message {
                "failed units:" => Section::Units,
                "failed user units:" => {
                    report.failed_user_units = Some(Vec::new());
                    Section::UserUnits
                }
                "sessions:" => Section::Sessions,
                _ => Section::Other,
            };
            if message.starts_with("graphical.target reached; gdm=active") {
                report.gdm_active = true;
            } else if let Some(seconds) = message.strip_prefix("desktop=active uptime=") {
                report.desktop_seconds = seconds.parse().ok();
            }
            continue;
        }
        if line.is_empty() {
            continue;
        }
        match section {
            Section::Units => report.failed_units.push(line.to_owned()),
            Section::UserUnits => report
                .failed_user_units
                .get_or_insert_default()
                .push(line.to_owned()),
            Section::Sessions => report.live_session |= is_live_session(line),
            Section::Other => {}
        }
    }
    report
}

/// A `loginctl list-sessions` line of user typhon on seat0: session, uid, user, seat.
fn is_live_session(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |word: &str| word.parse::<u32>().is_ok();
    matches!(words[..], [session, uid, "typhon", "seat0", ..] if number(session) && number(uid))
}

impl Report {
    /// Every reason why this boot does not pass.
    pub fn failures(&self, desktop_within: u64) -> Vec<String> {
        let mut failures = Vec::new();
        if !self.complete {
            failures.push("the live boot report is not complete".to_owned());
        }
        if !self.gdm_active {
            failures.push("gdm is not active".to_owned());
        }
        if !self.live_session {
            failures.push("no graphical session of user typhon on seat0".to_owned());
        }
        match self.desktop_seconds {
            None => failures.push("the desktop did not start".to_owned()),
            Some(seconds) if seconds > desktop_within => failures.push(format!(
                "the desktop took {seconds} s, the limit is {desktop_within} s"
            )),
            Some(_) => {}
        }
        for unit in &self.failed_units {
            failures.push(format!("failed unit: {unit}"));
        }
        match &self.failed_user_units {
            None => failures.push("the report has no failed user units section".to_owned()),
            Some(units) => {
                for unit in units {
                    failures.push(format!("failed user unit: {unit}"));
                }
            }
        }
        failures
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serial ports end lines with \r\n, and the firmware and kernel write to them too.
    const GOOD: &str = "BdsDxe: starting Boot0001\r\n\
        \x1b[2J\x1b[001;001HTYPHON-LIVE: multi-user.target reached; gdm=active; system=starting\r\n\
        TYPHON-LIVE: graphical.target reached; gdm=active; system=running\r\n\
        TYPHON-LIVE: failed units:\r\n\
        TYPHON-LIVE: sessions:\r\n\
        1 999 typhon seat0 1843 user tty2 no -\r\n\
        2 999 typhon - 1850 manager - no -\r\n\
        TYPHON-LIVE: desktop=active uptime=38\r\n\
        TYPHON-LIVE: failed user units:\r\n\
        TYPHON-LIVE: done\r\n";

    #[test]
    fn good_boot() {
        let report = parse(GOOD);
        assert_eq!(report.desktop_seconds, Some(38));
        assert_eq!(report.failures(120), Vec::<String>::new());
        assert!(is_complete(GOOD));
    }

    /// Changes one thing in the good report and returns the failures.
    fn broken(from: &str, to: &str) -> Vec<String> {
        assert!(GOOD.contains(from));
        parse(&GOOD.replace(from, to)).failures(120)
    }

    #[test]
    fn each_problem_fails_the_boot() {
        assert_eq!(
            broken(
                "graphical.target reached; gdm=active",
                "graphical.target reached; gdm=failed"
            ),
            ["gdm is not active"]
        );
        // The session manager alone (seat "-") is no graphical session.
        assert_eq!(
            broken("1 999 typhon seat0", "1 120 gdm-greeter seat0"),
            ["no graphical session of user typhon on seat0"]
        );
        assert_eq!(
            broken(
                "failed units:\r\n",
                "failed units:\r\nsssd.service loaded failed failed SSSD\r\n"
            ),
            ["failed unit: sssd.service loaded failed failed SSSD"]
        );
        assert_eq!(
            broken(
                "user units:\r\n",
                "user units:\r\nisled.service loaded failed failed Isle\r\n"
            ),
            ["failed user unit: isled.service loaded failed failed Isle"]
        );
        assert_eq!(
            broken("uptime=38", "uptime=121"),
            ["the desktop took 121 s, the limit is 120 s"]
        );
        assert_eq!(
            broken("desktop=active uptime=38", "desktop=inactive"),
            ["the desktop did not start"]
        );
        assert_eq!(
            broken("TYPHON-LIVE: done", ""),
            ["the live boot report is not complete"]
        );
    }

    #[test]
    fn terminal_codes_before_a_line_do_not_hide_it() {
        let line = "TYPHON-LIVE: graphical.target reached";
        let failures = broken(line, &format!("\x1b[2J\x1b[001;001H{line}"));
        assert_eq!(failures, Vec::<String>::new());
    }

    #[test]
    fn an_old_image_does_not_pass_unnoticed() {
        assert_eq!(
            broken("TYPHON-LIVE: failed user units:\r\n", ""),
            ["the report has no failed user units section"]
        );
        assert_eq!(parse("").failures(120).len(), 5);
    }
}
