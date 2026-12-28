pub mod apps;
pub mod doctor;
pub mod fix;
pub mod info;
pub mod install;
pub mod list;
pub mod remove;
pub mod run_cmd;
pub mod search;
pub mod update;

/// apt-get runs as root: only a plain package name goes there, no option and no "name-" (which removes).
/// The same rule as in typhon-pkg-engine.
pub fn package_name(name: &str) -> std::io::Result<&str> {
    let plain = name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && !name.ends_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | ':'));
    plain.then_some(name).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("not a package name: '{name}'"))
    })
}

#[cfg(test)]
mod tests {
    use super::package_name;

    #[test]
    fn only_plain_package_names() {
        for good in ["vim", "libstdc++6", "libc6:i386", "7zip"] {
            assert!(package_name(good).is_ok(), "{good}");
        }
        for bad in ["-oAPT::Update::Pre-Invoke::=id", "--purge", "sudo-", "./x.deb", "/tmp/x.deb", "a b", ""] {
            assert!(package_name(bad).is_err(), "{bad}");
        }
    }
}
