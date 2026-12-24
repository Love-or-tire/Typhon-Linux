mod config;
mod measure;
mod system;

use async_io::Timer;
use config::Config;
use futures_lite::future::race;
use futures_lite::StreamExt;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, MatchRule, MessageStream};

const DEFAULT_SLACK_NS: &[u8] = b"50000";
const AGENT_SLACK_NS: &[u8] = b"2000000";
const ULTRA_SLACK_NS: &[u8] = b"10000000";

#[derive(Clone, Copy, PartialEq, Eq)]
enum PinTag {
    Agent,
    AgentUltra,
}

fn set_power_profile(profile: &str) {
    let _ = Command::new("powerprofilesctl")
        .args(["set", profile])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn gsettings_set(schema: &str, key: &str, val: &str) {
    let _ = Command::new("gsettings")
        .args(["set", schema, key, val])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn set_vitals_interval(schema_dir: &str, seconds: i32) {
    if !std::path::Path::new(schema_dir).is_dir() {
        return; // Vitals extension not installed for this user.
    }
    let _ = Command::new("gsettings")
        .args([
            "--schemadir",
            schema_dir,
            "set",
            "org.gnome.shell.extensions.vitals",
            "update-time",
            &seconds.to_string(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn write_timerslack(pid: i32, val: &[u8]) {
    let _ = fs::write(format!("/proc/{pid}/timerslack_ns"), val);
}

fn set_affinity(pid: i32, cpus: &[usize]) -> bool {
    if cpus.is_empty() {
        return false;
    }
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        libc::CPU_ZERO(&mut set);
        for &cpu in cpus {
            libc::CPU_SET(cpu, &mut set);
        }
        libc::sched_setaffinity(pid, std::mem::size_of::<libc::cpu_set_t>(), &set) == 0
    }
}

/// Parses a kernel CPU list such as "4-11" or "0,2,4-7".
fn parse_cpu_list(text: &str) -> Vec<usize> {
    let mut cpus = Vec::new();
    for part in text.trim().split(',').filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => {
                if let (Ok(a), Ok(b)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                    cpus.extend(a..=b);
                }
            }
            None => {
                if let Ok(c) = part.trim().parse::<usize>() {
                    cpus.push(c);
                }
            }
        }
    }
    cpus
}

/// Efficiency cores as the kernel reports them on Intel hybrid CPUs (Alder Lake and later).
/// Empty on every other CPU: then the daemon never narrows affinity, it only adds timer slack.
/// (The old code assumed CPUs 4.. were E-cores on any machine with 8+ threads, which on an
/// AMD or non-hybrid Intel CPU just halved the cores every background app could use.)
fn detect_e_cores() -> Vec<usize> {
    fs::read_to_string("/sys/devices/cpu_atom/cpus")
        .map(|t| parse_cpu_list(&t))
        .unwrap_or_default()
}

/// "balanced" already leans to saving on battery (power-profiles-daemon asks the CPU for
/// balance_power there), so the slow profile is only for a nearly empty battery or an idle user.
fn target_profile(low_battery: bool, idle: bool) -> &'static str {
    if low_battery || idle {
        "power-saver"
    } else {
        "balanced"
    }
}

fn affinity(tid: i32) -> Vec<usize> {
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        if libc::sched_getaffinity(tid, std::mem::size_of::<libc::cpu_set_t>(), &mut set) != 0 {
            return Vec::new();
        }
        (0..libc::CPU_SETSIZE as usize)
            .filter(|&cpu| libc::CPU_ISSET(cpu, &set))
            .collect()
    }
}

/// Gives every thread of a process all CPUs back if it is held on exactly the E-cores.
/// Threads and child processes inherit the affinity, so an app started by a pinned worker, or
/// held by an older version of this daemon, stays slow until each of its threads is released.
fn release_threads(pid: i32, e_cores: &[usize], all: &[usize]) -> usize {
    let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) else {
        return 0;
    };
    let mut released = 0;
    for tid in tasks
        .flatten()
        .filter_map(|t| t.file_name().to_str()?.parse::<i32>().ok())
    {
        if affinity(tid) == e_cores && set_affinity(tid, all) {
            write_timerslack(tid, DEFAULT_SLACK_NS);
            released += 1;
        }
    }
    released
}

/// The kernel's online list: available_parallelism() follows this daemon's own
/// affinity/cgroup, and CPU ids need not be contiguous.
fn all_cpus() -> Vec<usize> {
    fs::read_to_string("/sys/devices/system/cpu/online")
        .map(|t| parse_cpu_list(&t))
        .unwrap_or_default()
}

/// Pid and name of every process of this user.
fn own_processes(uid: u32) -> Vec<(i32, String)> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let pid = e.file_name().to_str()?.parse::<i32>().ok()?;
            if e.metadata().ok()?.uid() != uid {
                return None;
            }
            let comm = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
            Some((pid, comm.trim().to_string()))
        })
        .collect()
}

/// Run when the service stops: nothing this daemon did outlives it.
fn restore_session() {
    let (e_cores, all) = (detect_e_cores(), all_cpus());
    if !e_cores.is_empty() && !all.is_empty() {
        for (pid, _) in own_processes(unsafe { libc::geteuid() }) {
            release_threads(pid, &e_cores, &all);
        }
    }
    let current = Command::new("powerprofilesctl").arg("get").output();
    if current.is_ok_and(|o| o.stdout.starts_with(b"power-saver")) {
        set_power_profile("balanced");
    }
}

struct PowerEngine {
    sys_bus: Connection,
    ses_bus: Connection,
    schema_vitals: String,
    config: Config,
    e_cores: Vec<usize>,
    my_uid: u32,

    on_battery: bool,
    pct: f64,
    ultra_saver: bool,
    user_idle: bool,
    current_profile: Option<&'static str>,
    idle_watch_id: u32,
    kbd_watch_id: u32,
    active_watch_id: u32,
    qos_interval_sec: u64,
    saved_kbd_brightness: Option<i32>,
    pinned_pids: HashMap<i32, PinTag>,
    /// Other processes already checked for an inherited E-core pin.
    checked: HashSet<i32>,
}

impl PowerEngine {
    async fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let sys_bus = Connection::system().await?;
        let ses_bus = Connection::session().await?;
        // Vitals' schemas live next to the extension: the user's own copy wins, then the
        // system-wide ones (typhon-desktop installs it under /usr/share).
        let home = std::env::var("HOME").unwrap_or_default();
        const VITALS_SCHEMAS: &str = "gnome-shell/extensions/Vitals@CoreCoding.com/schemas";
        let schema_vitals = [
            PathBuf::from(home)
                .join(".local/share")
                .join(VITALS_SCHEMAS),
            PathBuf::from("/usr/local/share").join(VITALS_SCHEMAS),
            PathBuf::from("/usr/share").join(VITALS_SCHEMAS),
        ]
        .into_iter()
        .find(|p| p.is_dir())
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();

        let e_cores = detect_e_cores();
        let my_uid = unsafe { libc::geteuid() };

        let mut engine = Self {
            sys_bus,
            ses_bus,
            schema_vitals,
            config: Config::load(),
            e_cores,
            my_uid,
            on_battery: false,
            pct: 100.0,
            ultra_saver: false,
            user_idle: false,
            current_profile: None,
            idle_watch_id: 0,
            kbd_watch_id: 0,
            active_watch_id: 0,
            qos_interval_sec: 10,
            saved_kbd_brightness: None,
            pinned_pids: HashMap::new(),
            checked: HashSet::new(),
        };

        engine.register_idle_watches().await;
        engine.refresh_power_source(true).await;
        Ok(engine)
    }

    /// Moves a process to the E-cores. Returns true when the process may be tagged as pinned:
    /// on CPUs without E-cores nothing is narrowed and only timer slack/nice are applied.
    fn pin_to_e_cores(&self, pid: i32) -> bool {
        if self.e_cores.is_empty() {
            return true;
        }
        set_affinity(pid, &self.e_cores)
    }

    async fn register_idle_watches(&mut self) {
        if let Ok(reply) = self
            .ses_bus
            .call_method(
                Some("org.gnome.Mutter.IdleMonitor"),
                "/org/gnome/Mutter/IdleMonitor/Core",
                Some("org.gnome.Mutter.IdleMonitor"),
                "AddIdleWatch",
                &(60000u64,),
            )
            .await
        {
            if let Ok(id) = reply.body().deserialize::<u32>() {
                self.idle_watch_id = id;
            }
        }
        if let Ok(reply) = self
            .ses_bus
            .call_method(
                Some("org.gnome.Mutter.IdleMonitor"),
                "/org/gnome/Mutter/IdleMonitor/Core",
                Some("org.gnome.Mutter.IdleMonitor"),
                "AddIdleWatch",
                &(30000u64,),
            )
            .await
        {
            if let Ok(id) = reply.body().deserialize::<u32>() {
                self.kbd_watch_id = id;
            }
        }
    }

    async fn arm_user_active_watch(&mut self) {
        if self.active_watch_id != 0 {
            return;
        }
        if let Ok(reply) = self
            .ses_bus
            .call_method(
                Some("org.gnome.Mutter.IdleMonitor"),
                "/org/gnome/Mutter/IdleMonitor/Core",
                Some("org.gnome.Mutter.IdleMonitor"),
                "AddUserActiveWatch",
                &(),
            )
            .await
        {
            if let Ok(id) = reply.body().deserialize::<u32>() {
                self.active_watch_id = id;
            }
        }
    }

    async fn set_kbd_backlight(&self, val: i32) {
        let _ = self
            .sys_bus
            .call_method(
                Some("org.freedesktop.UPower"),
                "/org/freedesktop/UPower/KbdBacklight",
                Some("org.freedesktop.UPower.KbdBacklight"),
                "SetBrightness",
                &(val,),
            )
            .await;
    }

    async fn get_kbd_backlight(&self) -> i32 {
        self.sys_bus
            .call_method(
                Some("org.freedesktop.UPower"),
                "/org/freedesktop/UPower/KbdBacklight",
                Some("org.freedesktop.UPower.KbdBacklight"),
                "GetBrightness",
                &(),
            )
            .await
            .ok()
            .and_then(|r| r.body().deserialize::<i32>().ok())
            .unwrap_or(0)
    }

    async fn set_screen_dimming(&self, enable: bool) {
        let _ = self
            .ses_bus
            .call_method(
                Some("org.gnome.Shell"),
                "/org/gnome/Shell/Brightness",
                Some("org.gnome.Shell.Brightness"),
                "SetDimming",
                &(enable,),
            )
            .await;
    }

    /// Background workers go to the E-cores; everything else is kept off that list. Apps are never
    /// slowed: a browser draws from many threads and processes, and holding any of them back shows
    /// as dropped frames. Priority (nice) is left alone, as a user service cannot lower it again.
    fn sync_qos_routing(&mut self, on_battery: bool) {
        let ultra = on_battery && (self.pct <= self.config.low_battery_percent);
        let (target_tag, slack) = if ultra {
            (PinTag::AgentUltra, ULTRA_SLACK_NS)
        } else {
            (PinTag::Agent, AGENT_SLACK_NS)
        };
        let all_cpus = all_cpus();
        let can_release = !self.e_cores.is_empty() && !all_cpus.is_empty();
        let mut alive_pids = HashSet::with_capacity(256);
        for (pid, comm) in own_processes(self.my_uid) {
            alive_pids.insert(pid);
            // The name is read every time: a worker can turn into an app by exec.
            if self.config.is_worker(&comm) {
                self.checked.remove(&pid);
                if self.pinned_pids.get(&pid) != Some(&target_tag) && self.pin_to_e_cores(pid) {
                    write_timerslack(pid, slack);
                    self.pinned_pids.insert(pid, target_tag);
                }
                continue;
            }
            self.pinned_pids.remove(&pid);
            if can_release && (!self.checked.contains(&pid) || affinity(pid) == self.e_cores) {
                // Checked only after a pass that found nothing: a held thread may have started
                // another one while this pass was running.
                if release_threads(pid, &self.e_cores, &all_cpus) == 0 {
                    self.checked.insert(pid);
                } else {
                    self.checked.remove(&pid);
                }
            }
        }
        self.pinned_pids.retain(|pid, _| alive_pids.contains(pid));
        self.checked.retain(|pid| alive_pids.contains(pid));
    }

    fn apply_target_profile(&mut self) {
        let wanted = target_profile(self.ultra_saver, self.user_idle);
        if self.current_profile != Some(wanted) {
            set_power_profile(wanted);
            self.current_profile = Some(wanted);
        }
    }

    async fn on_watch_fired(&mut self, wid: u32) {
        if wid == self.idle_watch_id {
            self.user_idle = true;
            self.arm_user_active_watch().await;
            self.apply_target_profile();
            self.sync_qos_routing(self.on_battery);
        } else if wid == self.kbd_watch_id {
            self.arm_user_active_watch().await;
            if self.on_battery {
                let cur_kbd = self.get_kbd_backlight().await;
                if cur_kbd > 0 {
                    self.saved_kbd_brightness = Some(cur_kbd);
                    self.set_kbd_backlight(0).await;
                }
                self.sync_qos_routing(true);
            }
        } else if wid == self.active_watch_id {
            self.active_watch_id = 0;
            self.user_idle = false;
            self.apply_target_profile();
            if let Some(saved) = self.saved_kbd_brightness.take() {
                if !self.ultra_saver {
                    self.set_kbd_backlight(saved).await;
                }
            }
            self.sync_qos_routing(self.on_battery);
        }
    }

    async fn refresh_power_source(&mut self, force: bool) {
        let mut on_bat = false;
        let mut pct = 100.0;

        if let Ok(r1) = self
            .sys_bus
            .call_method(
                Some("org.freedesktop.UPower"),
                "/org/freedesktop/UPower",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.freedesktop.UPower", "OnBattery"),
            )
            .await
        {
            if let Ok(val) = r1.body().deserialize::<OwnedValue>() {
                if let Ok(b) = bool::try_from(val) {
                    on_bat = b;
                }
            }
        }

        if let Ok(r2) = self
            .sys_bus
            .call_method(
                Some("org.freedesktop.UPower"),
                "/org/freedesktop/UPower/devices/DisplayDevice",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.freedesktop.UPower.Device", "Percentage"),
            )
            .await
        {
            if let Ok(val) = r2.body().deserialize::<OwnedValue>() {
                if let Ok(p) = f64::try_from(val) {
                    pct = p;
                }
            }
        }

        let changed_mode = force
            || (on_bat != self.on_battery)
            || ((pct <= self.config.low_battery_percent)
                != (self.pct <= self.config.low_battery_percent));
        self.on_battery = on_bat;
        self.pct = pct;
        self.ultra_saver = on_bat && (pct <= self.config.low_battery_percent);

        if changed_mode {
            if !on_bat {
                set_vitals_interval(&self.schema_vitals, 3);
                self.set_screen_dimming(false).await;
                if let Some(saved) = self.saved_kbd_brightness.take() {
                    self.set_kbd_backlight(saved).await;
                }
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "idle-dim",
                    "true",
                );
                gsettings_set("org.gnome.desktop.session", "idle-delay", "900");
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "sleep-inactive-ac-type",
                    "'nothing'",
                );
                self.sync_qos_routing(false);
                self.qos_interval_sec = 10;
            } else if pct > self.config.low_battery_percent {
                set_vitals_interval(&self.schema_vitals, 6);
                self.set_screen_dimming(false).await;
                if let Some(saved) = self.saved_kbd_brightness.take() {
                    self.set_kbd_backlight(saved).await;
                }
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "idle-dim",
                    "true",
                );
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "idle-brightness",
                    "20",
                );
                gsettings_set("org.gnome.desktop.session", "idle-delay", "300");
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "sleep-inactive-battery-timeout",
                    "900",
                );
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "sleep-inactive-battery-type",
                    "'nothing'",
                );
                self.sync_qos_routing(true);
                self.qos_interval_sec = 10;
            } else {
                set_vitals_interval(&self.schema_vitals, 10);
                self.set_screen_dimming(true).await;
                let cur_kbd = self.get_kbd_backlight().await;
                if cur_kbd > 0 {
                    self.saved_kbd_brightness = Some(cur_kbd);
                    self.set_kbd_backlight(0).await;
                }
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "idle-dim",
                    "true",
                );
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "idle-brightness",
                    "10",
                );
                gsettings_set("org.gnome.desktop.session", "idle-delay", "120");
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "sleep-inactive-battery-timeout",
                    "240",
                );
                gsettings_set(
                    "org.gnome.settings-daemon.plugins.power",
                    "sleep-inactive-battery-type",
                    "'suspend'",
                );
                self.sync_qos_routing(true);
                self.qos_interval_sec = 10;
            }
        }

        self.apply_target_profile();
    }
}

enum Event {
    Upower(String),
    IdleWatch(u32),
    QosTick,
    BusClosed,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--system") => return async_io::block_on(system::run()),
        Some("--system-restore") => {
            system::restore_saved();
            return Ok(());
        }
        Some("--restore") => {
            restore_session();
            return Ok(());
        }
        Some("--measure") => {
            return measure::run(args.get(1).and_then(|s| s.parse().ok()).unwrap_or(60));
        }
        _ => {}
    }
    let once = args.iter().any(|a| a == "--once");

    async_io::block_on(async {
        let mut engine = PowerEngine::new().await?;
        eprintln!(
            "typhon-powerd ready: on_battery={}, pct={:.1}%, pinned={}",
            engine.on_battery,
            engine.pct,
            engine.pinned_pids.len()
        );
        if once {
            return Ok(());
        }

        let upower_rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.UPower")?
            .interface("org.freedesktop.DBus.Properties")?
            .member("PropertiesChanged")?
            .build();
        let mut upower_stream =
            MessageStream::for_match_rule(upower_rule, &engine.sys_bus, Some(16)).await?;

        let idle_rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.gnome.Mutter.IdleMonitor")?
            .interface("org.gnome.Mutter.IdleMonitor")?
            .member("WatchFired")?
            .path("/org/gnome/Mutter/IdleMonitor/Core")?
            .build();
        let mut idle_stream =
            MessageStream::for_match_rule(idle_rule, &engine.ses_bus, Some(16)).await?;

        loop {
            let interval = Duration::from_secs(engine.qos_interval_sec.max(1));
            let ev = race(
                async {
                    Timer::after(interval).await;
                    Event::QosTick
                },
                race(
                    async {
                        loop {
                            match upower_stream.next().await {
                                Some(Ok(msg)) => {
                                    let path = msg
                                        .header()
                                        .path()
                                        .map(|p| p.as_str().to_string())
                                        .unwrap_or_default();
                                    return Event::Upower(path);
                                }
                                Some(Err(_)) => continue,
                                // The bus connection is gone: stop, so systemd (Restart=on-failure)
                                // starts a fresh daemon instead of one that waits forever.
                                None => return Event::BusClosed,
                            }
                        }
                    },
                    async {
                        loop {
                            match idle_stream.next().await {
                                Some(Ok(msg)) => {
                                    if let Ok(wid) = msg.body().deserialize::<u32>() {
                                        return Event::IdleWatch(wid);
                                    }
                                }
                                Some(Err(_)) => continue,
                                // The bus connection is gone: stop, so systemd (Restart=on-failure)
                                // starts a fresh daemon instead of one that waits forever.
                                None => return Event::BusClosed,
                            }
                        }
                    },
                ),
            )
            .await;

            match ev {
                Event::Upower(path) => {
                    if path == "/org/freedesktop/UPower"
                        || path == "/org/freedesktop/UPower/devices/DisplayDevice"
                        || path.contains("battery")
                    {
                        engine.refresh_power_source(false).await;
                    }
                }
                Event::IdleWatch(wid) => {
                    engine.on_watch_fired(wid).await;
                }
                Event::QosTick => {
                    engine.sync_qos_routing(engine.on_battery);
                }
                Event::BusClosed => {
                    return Err("D-Bus connection closed".into());
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_low_battery_or_an_idle_user_gets_the_slow_profile() {
        assert_eq!(target_profile(false, false), "balanced");
        assert_eq!(target_profile(true, false), "power-saver");
        assert_eq!(target_profile(false, true), "power-saver");
    }

    /// A process whose threads were all pinned (as the old daemon did to browsers) gets every CPU
    /// back, and one with a different affinity of its own is left alone.
    #[test]
    fn inherited_pins_are_released_on_every_thread() {
        let all = affinity(0);
        if all.len() < 3 {
            return;
        }
        let (fake_e, own) = (vec![all[0], all[1]], vec![all[2]]);
        let mut child = Command::new("python3")
            .args([
                "-c",
                "import threading,time;[threading.Thread(target=time.sleep,args=(9,)).start() for _ in range(3)]",
            ])
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let tasks = || {
            fs::read_dir(format!("/proc/{pid}/task"))
                .unwrap()
                .flatten()
                .map(|t| t.file_name().to_str().unwrap().parse::<i32>().unwrap())
                .collect::<Vec<_>>()
        };
        for _ in 0..200 {
            if tasks().len() == 4 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let tids = tasks();
        for &tid in &tids {
            assert!(set_affinity(tid, &fake_e));
        }
        set_affinity(tids[3], &own);
        let released = release_threads(pid, &fake_e, &all);
        let after: Vec<_> = tids.iter().map(|&t| affinity(t)).collect();
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(released, 3);
        assert!(after[..3].iter().all(|a| *a == all));
        assert_eq!(after[3], own);
    }
}
