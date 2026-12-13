//! `io.typhon.Share1` on the session bus, for the ShareByHand section of Settings.

use crate::share::{payload, Payload};
use crate::{load_config, url_decode, AppState, Store};
use std::sync::{Arc, Mutex};
use zbus::blocking::{connection, Connection};
use zbus::fdo;

pub const NAME: &str = "io.typhon.Share1";
pub const PATH: &str = "/io/typhon/Share1";

pub struct Share {
    pub state: Arc<Mutex<AppState>>,
    pub store: Store,
    /// `start_share` outside tests.
    pub start: fn(&Mutex<AppState>, Payload, u64) -> bool,
}

impl Share {
    fn begin(&self, what: Payload) -> fdo::Result<String> {
        let cfg = load_config(&self.store.config);
        if !cfg.enabled {
            return Err(fdo::Error::Failed("ShareByHand is switched off".into()));
        }
        let camera = (self.start)(&self.state, what, cfg.cam_timeout_secs);
        Ok(if camera { "camera" } else { "ready" }.to_owned())
    }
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
    fn set_lan_enabled(&mut self, value: bool) -> zbus::Result<()> {
        self.store
            .set_bool("lan_enabled", value)
            .map_err(|e| zbus::Error::Failure(e.to_string()))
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
                st.answer_pair(id, allow);
                true
            }
            None => false,
        }
    }

    /// Sends one link or some files to the phone. Returns `camera` when the camera is waiting
    /// for the gesture, `ready` when the phone can fetch at once.
    fn share(&mut self, items: Vec<String>) -> fdo::Result<String> {
        let what = payload(&items, url_decode).map_err(fdo::Error::InvalidArgs)?;
        self.begin(what)
    }

    /// Sends a piece of text, as a text file.
    fn share_text(&mut self, text: &str) -> fdo::Result<String> {
        if text.trim().is_empty() || text.len() > 1 << 20 {
            return Err(fdo::Error::InvalidArgs("empty or too long".into()));
        }
        let file = self.store.write_text(text).map_err(failed)?;
        self.begin(Payload::Files(vec![file]))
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
            start: |state, what, _| {
                state.lock().unwrap().shared = Some(what);
                false
            },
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
        // A refusal is remembered instead, so a retry does not raise the dialog again.
        state
            .lock()
            .unwrap()
            .answer_pair(("10.0.0.5".parse().unwrap(), "c".into()), false);
        assert_eq!(state.lock().unwrap().pair_rejected.len(), 1);

        store.set_bool("enabled", true).unwrap();
        let answer: String = proxy
            .call("Share", &(vec!["https://example.org/x".to_owned()],))
            .unwrap();
        assert_eq!(answer, "ready");
        assert_eq!(
            state.lock().unwrap().shared,
            Some(Payload::Url("https://example.org/x".into()))
        );
        let missing: zbus::Result<String> = proxy.call("Share", &(vec!["/no/such".to_owned()],));
        assert!(missing.is_err());
        let _: String = proxy.call("ShareText", &("xin chào",)).unwrap();
        match state.lock().unwrap().shared.clone() {
            Some(Payload::Files(files)) => {
                assert_eq!(fs::read_to_string(&files[0]).unwrap(), "xin chào")
            }
            other => panic!("{other:?}"),
        }
        // `Enabled` was switched off above.
        store.set_bool("enabled", false).unwrap();
        let off: zbus::Result<String> = proxy.call("ShareText", &("a",));
        assert!(off.is_err());

        let _ = daemon.kill();
        let _ = daemon.wait();
        fs::remove_dir_all(home).unwrap();
    }
}
