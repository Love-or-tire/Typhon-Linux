//! `io.typhon.Share1` on the session bus, for the ShareByHand section of Settings.

use crate::{load_config, AppState, Store};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::blocking::{connection, Connection};
use zbus::fdo;

pub const NAME: &str = "io.typhon.Share1";
pub const PATH: &str = "/io/typhon/Share1";

pub struct Share {
    pub state: Arc<Mutex<AppState>>,
    pub store: Store,
}

fn failed(e: std::io::Error) -> fdo::Error {
    fdo::Error::Failed(e.to_string())
}

#[zbus::interface(name = "io.typhon.Share1")]
impl Share {
    #[zbus(property)]
    fn enabled(&self) -> bool {
        load_config(&self.store.config).enabled
    }

    #[zbus(property)]
    fn set_enabled(&mut self, value: bool) -> zbus::Result<()> {
        self.store
            .set_bool("enabled", value)
            .map_err(|e| zbus::Error::Failure(e.to_string()))
    }

    #[zbus(property)]
    fn require_pairing(&self) -> bool {
        load_config(&self.store.config).require_pairing
    }

    #[zbus(property)]
    fn lan_enabled(&self) -> bool {
        load_config(&self.store.config).lan_enabled
    }

    #[zbus(property)]
    fn device_name(&self) -> String {
        load_config(&self.store.config).device_name
    }

    #[zbus(property)]
    fn inbox_dir(&self) -> String {
        load_config(&self.store.config)
            .inbox_dir
            .to_string_lossy()
            .into_owned()
    }

    fn list_devices(&self) -> fdo::Result<Vec<(String, String, u64)>> {
        self.store.devices().map_err(failed)
    }

    fn forget_device(&mut self, code: &str) -> fdo::Result<u32> {
        let removed = self.store.forget(code).map_err(failed)?;
        // Addresses trusted through a removed key must prove a key again.
        self.state.lock().unwrap().trusted.clear();
        Ok(removed)
    }

    /// The phone waiting for approval as (address, code); both empty if none.
    fn pending_pairing(&self) -> (String, String) {
        match &self.state.lock().unwrap().pair_pending {
            Some((ip, code)) => (ip.to_string(), code.clone()),
            None => Default::default(),
        }
    }

    /// Approves or refuses the waiting phone. The on-screen dialog is then ignored.
    fn answer_pairing(&mut self, code: &str, allow: bool) -> bool {
        let mut st = self.state.lock().unwrap();
        match st.pair_pending.take_if(|(_, waiting)| waiting == code) {
            Some(id) => {
                if allow {
                    st.pair_approved
                        .insert(id, Instant::now() + Duration::from_secs(300));
                }
                true
            }
            None => false,
        }
    }

    fn list_history(&self, limit: u32) -> fdo::Result<Vec<(u64, String, String, u64)>> {
        self.store.history(limit as usize).map_err(failed)
    }

    fn clear_history(&mut self) -> fdo::Result<()> {
        self.store.clear_history().map_err(failed)
    }
}

pub fn serve(builder: connection::Builder<'_>, share: Share) -> zbus::Result<Connection> {
    builder.name(NAME)?.serve_at(PATH, share)?.build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use zbus::blocking::Proxy;

    #[test]
    fn settings_can_manage_sharing_over_dbus() {
        let home = std::env::temp_dir().join(format!("sharebyhand-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let store = Store::at_home(&home);
        fs::create_dir_all(store.config.parent().unwrap()).unwrap();
        fs::write(&store.config, r#"{"device_name": "pc", "enabled": true}"#).unwrap();
        fs::write(
            &store.pairs,
            "key1\tphoneA\t10.0.0.2\t5\nkey2\tphoneA\t10.0.0.3\t9\n",
        )
        .unwrap();
        store.record("received", "a\tb.txt", 3).unwrap();
        store.record("sent", "c.png", 7).unwrap();
        let state = Arc::new(Mutex::new(AppState::new()));

        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("this test needs dbus-daemon");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let builder = || connection::Builder::address(address.trim()).unwrap();
        let share = Share {
            state: state.clone(),
            store: store.clone(),
        };
        let _server = serve(builder(), share).unwrap();
        let client = builder().build().unwrap();
        let proxy = Proxy::new(&client, NAME, PATH, NAME).unwrap();

        proxy.set_property("Enabled", false).unwrap();
        assert!(!load_config(&store.config).enabled);
        assert_eq!(load_config(&store.config).device_name, "pc");

        let devices: Vec<(String, String, u64)> = proxy.call("ListDevices", &()).unwrap();
        assert_eq!(devices, [("phoneA".into(), "10.0.0.3".into(), 9)]);
        let removed: u32 = proxy.call("ForgetDevice", &("phoneA",)).unwrap();
        assert_eq!(removed, 2);
        assert!(store.devices().unwrap().is_empty());

        let history: Vec<(u64, String, String, u64)> =
            proxy.call("ListHistory", &(10u32,)).unwrap();
        let names: Vec<_> = history.iter().map(|e| e.2.as_str()).collect();
        assert_eq!(names, ["c.png", "a b.txt"]);

        state.lock().unwrap().pair_pending = Some(("10.0.0.4".parse().unwrap(), "phoneB".into()));
        let wrong: bool = proxy.call("AnswerPairing", &("other", true)).unwrap();
        let right: bool = proxy.call("AnswerPairing", &("phoneB", true)).unwrap();
        assert!(!wrong && right);
        assert_eq!(state.lock().unwrap().pair_approved.len(), 1);

        let _ = daemon.kill();
        let _ = daemon.wait();
        fs::remove_dir_all(home).unwrap();
    }
}
