//! apt packages through PackageKit's D-Bus API. PackageKit takes care of the dpkg lock and of
//! repository signatures.

use super::Backend;
use async_trait::async_trait;
use futures_lite::StreamExt;
use typhon_common::{Result, TyphonError};
use typhon_dbus::{PackageInfo, PackageRef, PackageSource};
use zbus::zvariant::OwnedObjectPath;
use zbus::Connection;

// Bit fields of PkFilterEnum, PkTransactionFlagEnum, and values of PkExitEnum and PkInfoEnum.
const FILTER_INSTALLED: u64 = 1 << 2;
const FILTER_NEWEST: u64 = 1 << 16;
const FILTER_ARCH: u64 = 1 << 18;
const ONLY_TRUSTED: u64 = 1 << 1;
const EXIT_SUCCESS: u32 = 1;
const INFO_INSTALLED: u32 = 1;
const INFO_BLOCKED: u32 = 9;
const MAX_RESULTS: usize = 100;

#[zbus::proxy(
    interface = "org.freedesktop.PackageKit",
    default_service = "org.freedesktop.PackageKit",
    default_path = "/org/freedesktop/PackageKit"
)]
trait PackageKit {
    fn create_transaction(&self) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.PackageKit.Transaction",
    default_service = "org.freedesktop.PackageKit"
)]
trait Transaction {
    fn search_names(&self, filter: u64, values: &[&str]) -> zbus::Result<()>;
    fn resolve(&self, filter: u64, packages: &[&str]) -> zbus::Result<()>;
    fn get_packages(&self, filter: u64) -> zbus::Result<()>;
    fn refresh_cache(&self, force: bool) -> zbus::Result<()>;
    fn get_updates(&self, filter: u64) -> zbus::Result<()>;
    fn update_packages(&self, flags: u64, package_ids: &[&str]) -> zbus::Result<()>;
    fn install_packages(&self, flags: u64, package_ids: &[&str]) -> zbus::Result<()>;
    fn remove_packages(
        &self,
        flags: u64,
        package_ids: &[&str],
        allow_deps: bool,
        autoremove: bool,
    ) -> zbus::Result<()>;
}

/// One `Package` signal.
#[derive(Debug, Clone)]
struct Found {
    info: u32,
    package_id: String,
}

enum Request<'a> {
    Search(&'a str),
    Resolve(u64, &'a str),
    Installed,
    Install(&'a str),
    Remove(&'a str),
    Refresh,
    Updates,
    Update(&'a [String]),
}

pub struct PackageKit {
    connection: Connection,
}

fn pk(e: zbus::Error) -> TyphonError {
    TyphonError::package(format!("PackageKit: {e}"))
}

impl PackageKit {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }

    /// Runs one transaction and collects its packages. The signal stream is opened before the
    /// method call, so a fast transaction cannot finish unseen.
    async fn run(&self, request: Request<'_>) -> Result<Vec<Found>> {
        let manager = PackageKitProxy::new(&self.connection).await.map_err(pk)?;
        let path = manager.create_transaction().await.map_err(pk)?;
        let transaction = TransactionProxy::builder(&self.connection)
            .path(path)
            .map_err(pk)?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
            .map_err(pk)?;
        let mut signals = transaction
            .inner()
            .receive_all_signals()
            .await
            .map_err(pk)?;

        match request {
            Request::Search(query) => {
                transaction
                    .search_names(FILTER_NEWEST | FILTER_ARCH, &[query])
                    .await
            }
            Request::Resolve(filter, name) => transaction.resolve(filter, &[name]).await,
            Request::Installed => transaction.get_packages(FILTER_INSTALLED).await,
            Request::Install(id) => transaction.install_packages(ONLY_TRUSTED, &[id]).await,
            // Never take other packages with it, and keep automatic dependencies.
            Request::Remove(id) => {
                transaction
                    .remove_packages(ONLY_TRUSTED, &[id], false, false)
                    .await
            }
            Request::Refresh => transaction.refresh_cache(false).await,
            Request::Updates => transaction.get_updates(0).await,
            Request::Update(ids) => {
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                transaction.update_packages(ONLY_TRUSTED, &ids).await
            }
        }
        .map_err(pk)?;

        let mut found = Vec::new();
        let mut error = None;
        while let Some(signal) = signals.next().await {
            let header = signal.header();
            match header.member().map(|m| m.as_str()) {
                Some("Package") => {
                    let (info, package_id, _summary): (u32, String, String) =
                        signal.body().deserialize().map_err(pk)?;
                    found.push(Found {
                        info: info & 0xFFFF,
                        package_id,
                    });
                }
                Some("ErrorCode") => {
                    let (_code, details): (u32, String) =
                        signal.body().deserialize().map_err(pk)?;
                    error = Some(details);
                }
                Some("Finished") => {
                    let (exit, _runtime): (u32, u32) = signal.body().deserialize().map_err(pk)?;
                    return match (exit, error) {
                        (EXIT_SUCCESS, _) => Ok(found),
                        (_, Some(details)) => {
                            Err(TyphonError::package(format!("PackageKit: {details}")))
                        }
                        (code, None) => Err(TyphonError::package(format!(
                            "PackageKit: transaction ended with code {code}"
                        ))),
                    };
                }
                _ => {}
            }
        }
        Err(TyphonError::package("PackageKit stopped before finishing"))
    }

    /// Ids of everything upgradable. Updates held back by the distribution are left alone.
    async fn update_ids(&self) -> Result<Vec<String>> {
        self.run(Request::Refresh).await?;
        let found = self.run(Request::Updates).await?;
        Ok(found
            .into_iter()
            .filter(|f| f.info != INFO_BLOCKED)
            .map(|f| f.package_id)
            .collect())
    }

    /// The PackageKit id (`name;version;arch;data`) of a package in the wanted state.
    async fn package_id(&self, name: &str, installed: bool) -> Result<String> {
        let filter = if installed {
            FILTER_INSTALLED | FILTER_ARCH
        } else {
            FILTER_NEWEST | FILTER_ARCH
        };
        let found = self.run(Request::Resolve(filter, name)).await?;
        found
            .into_iter()
            .find(|f| installed || f.info != INFO_INSTALLED)
            .map(|f| f.package_id)
            .ok_or_else(|| {
                TyphonError::package(if installed {
                    format!("`{name}` is not installed")
                } else {
                    format!("`{name}` is not available or already installed")
                })
            })
    }
}

/// Turns a PackageKit id into our record. Ids with names we would refuse to act on are dropped.
fn to_info(package_id: &str) -> Option<PackageInfo> {
    let mut fields = package_id.split(';');
    let package = PackageRef::parse(&format!("apt:{}", fields.next()?)).ok()?;
    Some(PackageInfo {
        id: package.id(),
        name: package.name,
        version: fields.next()?.to_owned(),
        source: PackageSource::Apt,
    })
}

#[async_trait]
impl Backend for PackageKit {
    fn source(&self) -> PackageSource {
        PackageSource::Apt
    }

    async fn search(&self, query: &str) -> Result<Vec<PackageInfo>> {
        let found = self.run(Request::Search(query)).await?;
        Ok(found
            .iter()
            .filter_map(|f| to_info(&f.package_id))
            .take(MAX_RESULTS)
            .collect())
    }

    async fn install(&self, name: &str) -> Result<()> {
        let id = self.package_id(name, false).await?;
        self.run(Request::Install(&id)).await.map(drop)
    }

    async fn remove(&self, name: &str) -> Result<()> {
        let id = self.package_id(name, true).await?;
        self.run(Request::Remove(&id)).await.map(drop)
    }

    async fn list_installed(&self) -> Result<Vec<PackageInfo>> {
        let found = self.run(Request::Installed).await?;
        Ok(found
            .iter()
            .filter_map(|f| to_info(&f.package_id))
            .collect())
    }

    async fn info(&self, name: &str) -> Result<PackageInfo> {
        let found = self
            .run(Request::Resolve(FILTER_NEWEST | FILTER_ARCH, name))
            .await?;
        found
            .iter()
            .find_map(|f| to_info(&f.package_id))
            .ok_or_else(|| TyphonError::package(format!("`{name}` not found")))
    }

    async fn updates(&self) -> Result<Vec<PackageInfo>> {
        let ids = self.update_ids().await?;
        Ok(ids.iter().filter_map(|id| to_info(id)).collect())
    }

    async fn update_all(&self) -> Result<()> {
        let ids = self.update_ids().await?;
        if ids.is_empty() {
            return Ok(());
        }
        self.run(Request::Update(&ids)).await.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_ids_become_records() {
        let info = to_info("htop;3.4.1-5;amd64;ubuntu-resolute-main").unwrap();
        assert_eq!(info.id, "apt:htop");
        assert_eq!(info.version, "3.4.1-5");
        assert!(to_info("-bad;1;amd64;x").is_none());
        assert!(to_info("noversion").is_none());
    }

    /// Read-only queries against the PackageKit of the machine running the test:
    /// `cargo test -p typhon-pkgd -- --ignored`.
    #[tokio::test]
    #[ignore = "needs a running PackageKit"]
    async fn queries_the_real_packagekit() {
        let backend = PackageKit::new(Connection::system().await.unwrap());
        assert_eq!(backend.info("bash").await.unwrap().id, "apt:bash");
        let hits = backend.search("htop").await.unwrap();
        assert!(hits.iter().any(|p| p.id == "apt:htop"), "{hits:?}");
        assert!(backend
            .package_id("bash", true)
            .await
            .unwrap()
            .starts_with("bash;"));
        assert!(backend.package_id("bash", false).await.is_err());
        assert!(backend.info("typhon-no-such-package").await.is_err());
        let updates = backend.updates().await.unwrap();
        println!("{} apt updates", updates.len());
    }
}
