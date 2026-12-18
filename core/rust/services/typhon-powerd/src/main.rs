mod config;
mod measure;
mod system;

use async_io::Timer;
use config::Config;
use futures_lite::future::race;
use futures_lite::StreamExt;
use serde::Deserialize;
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
const APP_NAP_SLACK_NS: &[u8] = b"5000000";
const ULTRA_SLACK_NS: &[u8] = b"10000000";

#[derive(Clone, Copy, PartialEq, Eq)]
enum PinTag {
    Agent,
    AgentUltra,
    UltraFg,
    UltraBg,
    App,
    AppBat,
    AppAc,
}

#[derive(Deserialize)]
struct WindowInfo {
    #[serde(default)]
    focused: bool,
    #[serde(default)]
    pid: i32,
    #[serde(default)]
    wm_class: Option<String>,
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

fn gsettings_get(schema: &str, key: &str) -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", schema, key])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn set_nice_if_lower(pid: i32, target_nice: i32) {
    unsafe {
        *libc::__errno_location() = 0;
        let cur = libc::getpriority(libc::PRIO_PROCESS, pid as libc::id_t);
        if *libc::__errno_location() == 0 && cur < target_nice {
            libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, target_nice);
        }
    }
}

fn cmdline_is_utility(pid: i32) -> bool {
    let Ok(bytes) = fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let needle = b"--type=utility";
    bytes.windows(needle.len()).any(|w| w == needle)
}

struct PowerEngine {
    sys_bus: Connection,
    ses_bus: Connection,
    schema_vitals: String,
    config: Config,
    total_threads: usize,
    e_cores: Vec<usize>,
    my_uid: u32,
    // True only while the daemon itself turned animations off (low battery), so it never
    // turns them back on for a user who disabled them in Settings.
    animations_forced_off: bool,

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

        let total_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(12);
        let e_cores = detect_e_cores();
        let my_uid = unsafe { libc::geteuid() };

        let mut engine = Self {
            sys_bus,
            ses_bus,
            schema_vitals,
            config: Config::load(),
            total_threads,
            e_cores,
            my_uid,
            animations_forced_off: false,
            on_battery: false,
            pct: 100.0,
            ultra_saver: false,
            user_idle: false,
            current_profile: None,
            idle_watch_id: 0,
            kbd_watch_id: 0,
            active_watch_id: 0,
            qos_interval_sec: 6,
            saved_kbd_brightness: None,
            pinned_pids: HashMap::new(),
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

    fn unpin(&self, pid: i32) {
        if !self.e_cores.is_empty() {
            // Use the kernel's online list: available_parallelism() follows this daemon's own
            // affinity/cgroup and CPU ids need not be contiguous.
            let mut all = fs::read_to_string("/sys/devices/system/cpu/online")
                .map(|t| parse_cpu_list(&t))
                .unwrap_or_default();
            if all.is_empty() {
                all = (0..self.total_threads).collect();
            }
            set_affinity(pid, &all);
        }
    }

    fn force_animations_off(&mut self) {
        if gsettings_get("org.gnome.desktop.interface", "enable-animations").as_deref()
            == Some("true")
        {
            gsettings_set("org.gnome.desktop.interface", "enable-animations", "false");
            self.animations_forced_off = true;
        }
    }

    fn restore_animations(&mut self) {
        if self.animations_forced_off {
            gsettings_set("org.gnome.desktop.interface", "enable-animations", "true");
            self.animations_forced_off = false;
        }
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

    async fn get_focused_window_info(&self) -> (i32, String) {
        let Ok(reply) = self
            .ses_bus
            .call_method(
                Some("dev.avifenesh.ComputerUseLinux.WindowControl"),
                "/dev/avifenesh/ComputerUseLinux/WindowControl",
                Some("dev.avifenesh.ComputerUseLinux.WindowControl"),
                "ListWindows",
                &(),
            )
            .await
        else {
            return (-1, String::new());
        };
        let Ok(json_str) = reply.body().deserialize::<String>() else {
            return (-1, String::new());
        };
        let Ok(wins) = serde_json::from_str::<Vec<WindowInfo>>(&json_str) else {
            return (-1, String::new());
        };
        for w in wins {
            if w.focused {
                return (w.pid, w.wm_class.unwrap_or_default().to_ascii_lowercase());
            }
        }
        (-1, String::new())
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

    async fn sync_qos_routing(&mut self, on_battery: bool) {
        let ultra = on_battery && (self.pct <= self.config.low_battery_percent);
        let (focused_pid, focused_cls) = self.get_focused_window_info().await;

        let mut focused_comm_hint: Option<String> = None;
        if focused_pid > 0 {
            if let Ok(s) = fs::read_to_string(format!("/proc/{focused_pid}/comm")) {
                let t = s.trim();
                if !t.is_empty() {
                    focused_comm_hint = Some(t.to_string());
                }
            }
        }
        if focused_comm_hint.is_none() && !focused_cls.is_empty() {
            if focused_cls.contains("chrome") {
                focused_comm_hint = Some("chrome".to_string());
            } else if focused_cls.contains("antigravity") {
                focused_comm_hint = Some("antigravity".to_string());
            } else if focused_cls.contains("claude") {
                focused_comm_hint = Some("claude-desktop".to_string());
            } else if focused_cls.contains("zalo") {
                focused_comm_hint = Some("zalo".to_string());
            }
        }

        // The focused window comes from an optional helper service. Without it the daemon
        // cannot tell the foreground app apart, so it must not slow any GUI app down
        // (before, every GUI app, the one in use included, was moved to the E-cores).
        let focus_known = focused_pid > 0 || !focused_cls.is_empty();

        let mut alive_pids = HashSet::with_capacity(256);
        let Ok(entries) = fs::read_dir("/proc") else {
            return;
        };

        for entry in entries.flatten() {
            let fname = entry.file_name();
            let Some(name_str) = fname.to_str() else {
                continue;
            };
            let Ok(pid) = name_str.parse::<i32>() else {
                continue;
            };
            alive_pids.insert(pid);

            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.uid() != self.my_uid {
                continue;
            }
            let Ok(comm_raw) = fs::read_to_string(format!("/proc/{pid}/comm")) else {
                continue;
            };
            let comm = comm_raw.trim();

            if self.config.is_worker(comm) || (comm == "agy" && pid != focused_pid) {
                let target_tag = if ultra {
                    PinTag::AgentUltra
                } else {
                    PinTag::Agent
                };
                if self.pinned_pids.get(&pid) != Some(&target_tag) && self.pin_to_e_cores(pid) {
                    write_timerslack(
                        pid,
                        if ultra {
                            ULTRA_SLACK_NS
                        } else {
                            AGENT_SLACK_NS
                        },
                    );
                    set_nice_if_lower(pid, if ultra { 10 } else { 5 });
                    self.pinned_pids.insert(pid, target_tag);
                }
                continue;
            }

            if !self.config.is_gui_app(comm) {
                continue;
            }

            if !focus_known {
                if self.pinned_pids.remove(&pid).is_some() {
                    self.unpin(pid);
                    write_timerslack(pid, DEFAULT_SLACK_NS);
                }
                continue;
            }

            let is_focused_app = (pid == focused_pid) || focused_comm_hint.as_deref() == Some(comm);

            if ultra {
                let (slack, tag) = if is_focused_app && !self.user_idle {
                    (AGENT_SLACK_NS, PinTag::UltraFg)
                } else {
                    (ULTRA_SLACK_NS, PinTag::UltraBg)
                };
                if self.pinned_pids.get(&pid) != Some(&tag) && self.pin_to_e_cores(pid) {
                    write_timerslack(pid, slack);
                    self.pinned_pids.insert(pid, tag);
                }
            } else if is_focused_app && !self.user_idle {
                if cmdline_is_utility(pid) {
                    if self.pinned_pids.get(&pid) != Some(&PinTag::App) && self.pin_to_e_cores(pid)
                    {
                        write_timerslack(pid, APP_NAP_SLACK_NS);
                        self.pinned_pids.insert(pid, PinTag::App);
                    }
                } else if self.pinned_pids.contains_key(&pid) {
                    self.unpin(pid);
                    write_timerslack(pid, DEFAULT_SLACK_NS);
                    self.pinned_pids.remove(&pid);
                }
            } else {
                let (slack, tag) = if on_battery {
                    (APP_NAP_SLACK_NS, PinTag::AppBat)
                } else {
                    (AGENT_SLACK_NS, PinTag::AppAc)
                };
                if self.pinned_pids.get(&pid) != Some(&tag) && self.pin_to_e_cores(pid) {
                    write_timerslack(pid, slack);
                    self.pinned_pids.insert(pid, tag);
                }
            }
        }

        self.pinned_pids.retain(|pid, _| alive_pids.contains(pid));
    }

    fn apply_target_profile(&mut self) {
        let wanted = if self.on_battery || self.user_idle {
            "power-saver"
        } else {
            "balanced"
        };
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
            self.sync_qos_routing(self.on_battery).await;
        } else if wid == self.kbd_watch_id {
            self.arm_user_active_watch().await;
            if self.on_battery {
                let cur_kbd = self.get_kbd_backlight().await;
                if cur_kbd > 0 {
                    self.saved_kbd_brightness = Some(cur_kbd);
                    self.set_kbd_backlight(0).await;
                }
                self.sync_qos_routing(true).await;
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
            self.sync_qos_routing(self.on_battery).await;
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
                self.restore_animations();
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
                self.sync_qos_routing(false).await;
                self.qos_interval_sec = 6;
            } else if pct > self.config.low_battery_percent {
                set_vitals_interval(&self.schema_vitals, 6);
                self.restore_animations();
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
                self.sync_qos_routing(true).await;
                self.qos_interval_sec = 5;
            } else {
                set_vitals_interval(&self.schema_vitals, 10);
                self.force_animations_off();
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
                self.sync_qos_routing(true).await;
                self.qos_interval_sec = 5;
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
                    engine.sync_qos_routing(engine.on_battery).await;
                }
                Event::BusClosed => {
                    return Err("D-Bus connection closed".into());
                }
            }
        }
    })
}
