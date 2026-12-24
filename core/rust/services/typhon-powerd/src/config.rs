//! Rules read from /etc/typhon/powerd.json (or ~/.config/typhon/powerd.json, which wins).
//! A missing file or field keeps the built-in value.

use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Process names (`/proc/<pid>/comm`) of background workers that always run on the efficiency cores.
    pub workers: Vec<String>,
    /// At or below this battery percentage on battery power, save as much as possible.
    pub low_battery_percent: f64,
}

impl Default for Config {
    fn default() -> Self {
        serde_json::from_str::<Builtin>(include_str!("../data/powerd.json"))
            .map(|b| Config {
                workers: b.workers,
                low_battery_percent: b.low_battery_percent,
            })
            .expect("data/powerd.json is checked by the tests")
    }
}

/// The shipped file must name every field, so it cannot use `Config`'s defaults.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Builtin {
    workers: Vec<String>,
    low_battery_percent: f64,
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let config: Config = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if !(0.0..=100.0).contains(&config.low_battery_percent) {
            return Err("low_battery_percent must be between 0 and 100".into());
        }
        Ok(config)
    }

    pub fn load() -> Self {
        let user = std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".config/typhon/powerd.json"));
        for path in user
            .into_iter()
            .chain([PathBuf::from("/etc/typhon/powerd.json")])
        {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            match Self::parse(&text) {
                Ok(config) => return config,
                Err(e) => eprintln!("{}: {e}; skipped", path.display()),
            }
        }
        Self::default()
    }

    pub fn is_worker(&self, comm: &str) -> bool {
        self.workers.iter().any(|a| a == comm)
    }
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn built_in_rules_load() {
        let config = Config::default();
        assert!(!config.is_worker("claude-desktop"));
        assert!(config.is_worker("rustc"));
        assert_eq!(config.low_battery_percent, 10.0);
    }

    #[test]
    fn a_file_overrides_only_what_it_names() {
        let config = Config::parse(r#"{"low_battery_percent": 5}"#).unwrap();
        assert_eq!(config.low_battery_percent, 5.0);
        assert!(config.is_worker("rustc"));
    }

    #[test]
    fn typos_and_bad_values_are_rejected() {
        assert!(Config::parse(r#"{"worker": []}"#).is_err());
        assert!(Config::parse(r#"{"low_battery_percent": 250}"#).is_err());
    }
}
