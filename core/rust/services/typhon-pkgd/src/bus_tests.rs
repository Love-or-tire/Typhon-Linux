//! Tests over a private D-Bus daemon: the service as clients see it, and the PackageKit and polkit
//! clients against stand-ins for both.

use crate::auth::{self, Authorizer, Polkit};
use crate::backends::{packagekit::PackageKit, Backend};
use crate::service::tests::{Mock, Rule};
use crate::service::PackageService;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use typhon_dbus::PackagesProxy;
use zbus::connection::{Builder, Connection};
use zbus::object_server::{ObjectServer, SignalEmitter};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    fn start() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("these tests need dbus-daemon");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
        }
    }

    fn builder(&self) -> Builder<'_> {
        Builder::address(self.address.as_str()).unwrap()
    }

    async fn client(&self) -> Connection {
        self.builder().build().await.unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

async fn serve(bus: &Bus, mock: &Mock, allow: bool) -> Connection {
    let service = PackageService::new(vec![Box::new(mock.clone())], Box::new(Rule(allow)));
    bus.builder()
        .name("io.typhon.Packages1")
        .unwrap()
        .serve_at("/io/typhon/Packages1", service)
        .unwrap()
        .build()
        .await
        .unwrap()
}

#[tokio::test]
async fn clients_reach_the_service_over_dbus() {
    let bus = Bus::start();
    let mock = Mock::default();
    let _server = serve(&bus, &mock, true).await;
    let client = PackagesProxy::new(&bus.client().await).await.unwrap();

    client.install("apt:htop").await.unwrap();
    client.remove("htop").await.unwrap();
    assert!(client.list_installed().await.unwrap().is_empty());
    let bad = client.install("apt:--purge").await.unwrap_err().to_string();
    assert!(bad.contains("InvalidArgs"), "{bad}");
    assert_eq!(
        *mock.calls.lock().unwrap(),
        ["install htop", "remove htop", "list"]
    );
}

#[tokio::test]
async fn a_refusal_reaches_the_client() {
    let bus = Bus::start();
    let mock = Mock::default();
    let _server = serve(&bus, &mock, false).await;
    let client = PackagesProxy::new(&bus.client().await).await.unwrap();

    let error = client.install("apt:htop").await.unwrap_err().to_string();
    assert!(error.contains("AccessDenied"), "{error}");
    assert!(mock.calls.lock().unwrap().is_empty());
}

/// Records what the daemon asked PackageKit to change.
type Log = Arc<Mutex<Vec<String>>>;

struct FakeManager {
    log: Log,
    next: u32,
}

#[zbus::interface(name = "org.freedesktop.PackageKit")]
impl FakeManager {
    async fn create_transaction(
        &mut self,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> OwnedObjectPath {
        self.next += 1;
        let path = format!("/t/{}", self.next);
        let log = self.log.clone();
        server
            .at(path.as_str(), FakeTransaction { log })
            .await
            .unwrap();
        ObjectPath::try_from(path).unwrap().into()
    }
}

struct FakeTransaction {
    log: Log,
}

#[zbus::interface(name = "org.freedesktop.PackageKit.Transaction")]
impl FakeTransaction {
    async fn resolve(
        &self,
        filter: u64,
        packages: Vec<String>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let installed_only = filter & (1 << 2) != 0;
        let (info, data) = if installed_only {
            (1, "installed")
        } else {
            (2, "stable")
        };
        // `gone` is not installed.
        if !(installed_only && packages[0] == "gone") {
            let id = format!("{};1.0;amd64;{data}", packages[0]);
            Self::package(&emitter, info, &id, "").await.unwrap();
        }
        Self::finished(&emitter, 1, 0).await.unwrap();
    }

    async fn refresh_cache(
        &self,
        _force: bool,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        Self::finished(&emitter, 1, 0).await.unwrap();
    }

    async fn get_updates(&self, _filter: u64, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        // 9 is "blocked": held back by the distribution.
        for (info, id) in [(5, "htop;2.0;amd64;new"), (9, "held;2.0;amd64;new")] {
            Self::package(&emitter, info, id, "").await.unwrap();
        }
        Self::finished(&emitter, 1, 0).await.unwrap();
    }

    async fn update_packages(
        &self,
        flags: u64,
        ids: Vec<String>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        self.log
            .lock()
            .unwrap()
            .push(format!("update {flags} {}", ids.join(",")));
        Self::finished(&emitter, 1, 0).await.unwrap();
    }

    async fn install_packages(
        &self,
        flags: u64,
        ids: Vec<String>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        self.log
            .lock()
            .unwrap()
            .push(format!("install {flags} {}", ids.join(",")));
        if ids[0].starts_with("broken;") {
            Self::error_code(&emitter, 1, "no space left")
                .await
                .unwrap();
            Self::finished(&emitter, 2, 0).await.unwrap();
        } else {
            Self::finished(&emitter, 1, 0).await.unwrap();
        }
    }

    async fn remove_packages(
        &self,
        flags: u64,
        ids: Vec<String>,
        allow_deps: bool,
        autoremove: bool,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        self.log.lock().unwrap().push(format!(
            "remove {flags} {} {allow_deps} {autoremove}",
            ids.join(",")
        ));
        Self::finished(&emitter, 1, 0).await.unwrap();
    }

    #[zbus(signal)]
    async fn package(
        emitter: &SignalEmitter<'_>,
        info: u32,
        package_id: &str,
        summary: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn error_code(emitter: &SignalEmitter<'_>, code: u32, details: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn finished(emitter: &SignalEmitter<'_>, exit: u32, runtime: u32) -> zbus::Result<()>;
}

#[tokio::test]
async fn apt_changes_go_through_packagekit_transactions() {
    let bus = Bus::start();
    let log = Log::default();
    let _fake = bus
        .builder()
        .name("org.freedesktop.PackageKit")
        .unwrap()
        .serve_at(
            "/org/freedesktop/PackageKit",
            FakeManager {
                log: log.clone(),
                next: 0,
            },
        )
        .unwrap()
        .build()
        .await
        .unwrap();
    let backend = PackageKit::new(bus.client().await);

    backend.install("htop").await.unwrap();
    backend.remove("htop").await.unwrap();
    let failed = backend.install("broken").await.unwrap_err().to_string();
    assert!(failed.contains("no space left"), "{failed}");
    assert!(backend.remove("gone").await.is_err());
    let updates = backend.updates().await.unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].id, "apt:htop");
    backend.update_all().await.unwrap();
    assert_eq!(
        *log.lock().unwrap(),
        [
            "install 2 htop;1.0;amd64;stable",
            "remove 2 htop;1.0;amd64;installed false false",
            "install 2 broken;1.0;amd64;stable",
            "update 2 htop;2.0;amd64;new",
        ]
    );
}

/// Authorizes only the action it was told to, and notes who asked.
struct FakeAuthority {
    log: Log,
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl FakeAuthority {
    fn check_authorization(
        &self,
        subject: (String, HashMap<String, OwnedValue>),
        action_id: String,
        _details: HashMap<String, String>,
        _flags: u32,
        _cancellation_id: String,
    ) -> (bool, bool, HashMap<String, String>) {
        let name = String::try_from(subject.1["name"].try_clone().unwrap()).unwrap();
        self.log
            .lock()
            .unwrap()
            .push(format!("{} {name} {action_id}", subject.0));
        (action_id == auth::INSTALL, false, HashMap::new())
    }
}

#[tokio::test]
async fn polkit_is_asked_about_the_caller() {
    let bus = Bus::start();
    let log = Log::default();
    let _fake = bus
        .builder()
        .name("org.freedesktop.PolicyKit1")
        .unwrap()
        .serve_at(
            "/org/freedesktop/PolicyKit1/Authority",
            FakeAuthority { log: log.clone() },
        )
        .unwrap()
        .build()
        .await
        .unwrap();
    let polkit = Polkit::new(bus.client().await);

    polkit.check(":1.42", auth::INSTALL).await.unwrap();
    assert!(polkit.check(":1.42", auth::REMOVE).await.is_err());
    assert_eq!(
        log.lock().unwrap()[0],
        "system-bus-name :1.42 io.typhon.packages.install"
    );
}
