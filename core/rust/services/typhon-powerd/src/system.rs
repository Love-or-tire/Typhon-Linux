//! Root half of the daemon (`typhon-powerd --system`): kernel power knobs a user service cannot
//! write. Applied on battery, put back on AC and when the unit stops.

use futures_lite::StreamExt;
use std::fs;
use std::path::{Path, PathBuf};
use zbus::zvariant::OwnedValue;
use zbus::{Connection, MatchRule, MessageStream};

const STATE: &str = "/run/typhon-powerd/saved";

/// Knobs with one fixed file each. A file the kernel does not have is skipped.
const KNOBS: [(&str, &str); 3] = [
    ("sys/module/pcie_aspm/parameters/policy", "powersave"),
    ("proc/sys/kernel/nmi_watchdog", "0"),
    ("proc/sys/vm/dirty_writeback_centisecs", "1500"),
];

/// "[default] performance powersave" -> "default"; a plain value is returned trimmed.
fn current_value(text: &str) -> &str {
    text.split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'))
        .map_or(text.trim(), |(value, _)| value)
}

/// Every knob under `root` with its battery value. PCI devices get runtime power management.
/// USB is left alone: autosuspend can drop storage, network adapters and input devices.
fn targets(root: &Path) -> Vec<(PathBuf, &'static str)> {
    let mut all: Vec<_> = KNOBS.iter().map(|(p, v)| (root.join(p), *v)).collect();
    if let Ok(devices) = fs::read_dir(root.join("sys/bus/pci/devices")) {
        all.extend(
            devices
                .flatten()
                .map(|d| (d.path().join("power/control"), "auto")),
        );
    }
    all
}

/// Writes the battery values, remembering in `state` what each file held before.
pub fn apply(root: &Path, state: &Path) {
    // A state file means the values are already applied: saving again would record our own.
    if state.exists() {
        return;
    }
    let mut saved = String::new();
    for (path, wanted) in targets(root) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let old = current_value(&text);
        if old == wanted {
            continue;
        }
        match fs::write(&path, wanted) {
            Ok(()) => saved.push_str(&format!("{}\t{old}\n", path.display())),
            // e.g. ASPM stays under BIOS control and refuses the write.
            Err(e) => eprintln!("{}: {e}", path.display()),
        }
    }
    if let Some(dir) = state.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Err(e) = fs::write(state, saved) {
        eprintln!("{}: {e}", state.display());
    }
}

pub fn restore(state: &Path) {
    let Ok(saved) = fs::read_to_string(state) else {
        return;
    };
    for (path, old) in saved.lines().filter_map(|l| l.split_once('\t')) {
        if let Err(e) = fs::write(path, old) {
            eprintln!("{path}: {e}");
        }
    }
    let _ = fs::remove_file(state);
}

pub fn restore_saved() {
    restore(Path::new(STATE));
}

async fn on_battery(bus: &Connection) -> Option<bool> {
    let reply = bus
        .call_method(
            Some("org.freedesktop.UPower"),
            "/org/freedesktop/UPower",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.freedesktop.UPower", "OnBattery"),
        )
        .await
        .ok()?;
    bool::try_from(reply.body().deserialize::<OwnedValue>().ok()?).ok()
}

pub async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let bus = Connection::system().await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.UPower")?
        .path("/org/freedesktop/UPower")?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .build();
    let mut changes = MessageStream::for_match_rule(rule, &bus, Some(16)).await?;
    loop {
        match on_battery(&bus).await {
            Some(true) => apply(Path::new("/"), Path::new(STATE)),
            Some(false) => restore_saved(),
            None => eprintln!("UPower did not answer"),
        }
        if changes.next().await.is_none() {
            return Err("D-Bus connection closed".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_then_restore_puts_the_old_values_back() {
        let root = std::env::temp_dir().join(format!("powerd-test-{}", std::process::id()));
        let aspm = root.join("sys/module/pcie_aspm/parameters/policy");
        let pci = root.join("sys/bus/pci/devices/0000:00:01.0/power/control");
        let state = root.join("run/saved");
        for (path, text) in [(&aspm, "[default] performance powersave\n"), (&pci, "on\n")] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        apply(&root, &state);
        assert_eq!(fs::read_to_string(&aspm).unwrap(), "powersave");
        assert_eq!(fs::read_to_string(&pci).unwrap(), "auto");
        apply(&root, &state); // a second battery signal must keep the first saved values
        restore(&state);
        assert_eq!(fs::read_to_string(&aspm).unwrap(), "default");
        assert_eq!(fs::read_to_string(&pci).unwrap(), "on");
        assert!(!state.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
