use crate::auth::{self, Authorizer};
use crate::backends::Backend;
use typhon_common::TyphonError;
use typhon_dbus::{PackageInfo, PackageRef};
use zbus::fdo;
use zbus::message::Header;

/// Main package management service (`io.typhon.Packages1`).
pub struct PackageService {
    backends: Vec<Box<dyn Backend>>,
    authorizer: Box<dyn Authorizer>,
}

fn to_fdo(e: TyphonError) -> fdo::Error {
    match e {
        TyphonError::PermissionDenied(_) => fdo::Error::AccessDenied(e.to_string()),
        TyphonError::InvalidArgument(_) => fdo::Error::InvalidArgs(e.to_string()),
        _ => fdo::Error::Failed(e.to_string()),
    }
}

fn sender(header: &Header<'_>) -> fdo::Result<String> {
    header
        .sender()
        .map(|s| s.to_string())
        .ok_or_else(|| fdo::Error::AccessDenied("caller has no bus name".into()))
}

impl PackageService {
    pub fn new(backends: Vec<Box<dyn Backend>>, authorizer: Box<dyn Authorizer>) -> Self {
        Self {
            backends,
            authorizer,
        }
    }

    fn resolve(&self, id: &str) -> fdo::Result<(&dyn Backend, PackageRef)> {
        let package = PackageRef::parse(id).map_err(fdo::Error::InvalidArgs)?;
        let backend = self
            .backends
            .iter()
            .find(|b| b.source() == package.source)
            .ok_or_else(|| fdo::Error::NotSupported(format!("no backend for {id}")))?;
        Ok((backend.as_ref(), package))
    }

    /// Validates the id, then asks polkit, then acts.
    async fn change(&self, caller: &str, id: &str, action: &str) -> fdo::Result<()> {
        let (backend, package) = self.resolve(id)?;
        self.authorizer
            .check(caller, action)
            .await
            .map_err(to_fdo)?;
        tracing::info!("{action} {} for {caller}", package.id());
        if action == auth::INSTALL {
            backend.install(&package.name).await.map_err(to_fdo)
        } else {
            backend.remove(&package.name).await.map_err(to_fdo)
        }
    }

    /// Every backend is tried, so a broken one does not keep the others out of date; the first
    /// error is reported afterwards.
    async fn upgrade(&self, caller: &str) -> fdo::Result<()> {
        self.authorizer
            .check(caller, auth::UPDATE)
            .await
            .map_err(to_fdo)?;
        tracing::info!("update everything for {caller}");
        let mut first_error = None;
        for backend in &self.backends {
            if let Err(e) = backend.update_all().await {
                tracing::warn!("{:?} backend: {e}", backend.source());
                first_error.get_or_insert(e);
            }
        }
        first_error.map_or(Ok(()), |e| Err(to_fdo(e)))
    }

    /// Joins the answers of all backends. One broken backend does not hide the others, but if
    /// every backend fails the first error is returned.
    async fn collect(&self, query: Option<&str>) -> fdo::Result<Vec<PackageInfo>> {
        let mut packages = Vec::new();
        let mut first_error = None;
        let mut answered = false;
        for backend in &self.backends {
            let result = match query {
                Some(query) => backend.search(query).await,
                None => backend.list_installed().await,
            };
            match result {
                Ok(found) => {
                    answered = true;
                    packages.extend(found);
                }
                Err(e) => {
                    tracing::warn!("{:?} backend: {e}", backend.source());
                    first_error.get_or_insert(e);
                }
            }
        }
        match first_error {
            Some(e) if !answered => Err(to_fdo(e)),
            _ => Ok(packages),
        }
    }
}

#[zbus::interface(name = "io.typhon.Packages1")]
impl PackageService {
    async fn search(&self, query: &str) -> fdo::Result<Vec<PackageInfo>> {
        let query = query.trim();
        if query.len() < 2 || query.len() > 100 || query.starts_with('-') {
            return Err(fdo::Error::InvalidArgs("unusable search text".into()));
        }
        self.collect(Some(query)).await
    }

    async fn install(&self, id: &str, #[zbus(header)] header: Header<'_>) -> fdo::Result<()> {
        self.change(&sender(&header)?, id, auth::INSTALL).await
    }

    async fn remove(&self, id: &str, #[zbus(header)] header: Header<'_>) -> fdo::Result<()> {
        self.change(&sender(&header)?, id, auth::REMOVE).await
    }

    async fn get_info(&self, id: &str) -> fdo::Result<PackageInfo> {
        let (backend, package) = self.resolve(id)?;
        backend.info(&package.name).await.map_err(to_fdo)
    }

    async fn list_installed(&self) -> fdo::Result<Vec<PackageInfo>> {
        self.collect(None).await
    }

    /// Refreshes the package lists and returns what has a newer version. A backend that cannot
    /// answer is an error here: "up to date" must not mean "could not look".
    async fn list_updates(&self) -> fdo::Result<Vec<PackageInfo>> {
        let mut packages = Vec::new();
        for backend in &self.backends {
            packages.extend(backend.updates().await.map_err(to_fdo)?);
        }
        Ok(packages)
    }

    async fn update_all(&self, #[zbus(header)] header: Header<'_>) -> fdo::Result<()> {
        self.upgrade(&sender(&header)?).await
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::sync::{Arc, Mutex};
    use typhon_common::Result;
    use typhon_dbus::PackageSource;

    #[derive(Clone, Default)]
    pub(crate) struct Mock {
        pub(crate) calls: Arc<Mutex<Vec<String>>>,
        broken: bool,
    }

    impl Mock {
        fn record(&self, call: String) -> Result<()> {
            if self.broken {
                return Err(TyphonError::package("broken"));
            }
            self.calls.lock().unwrap().push(call);
            Ok(())
        }
    }

    #[async_trait]
    impl Backend for Mock {
        fn source(&self) -> PackageSource {
            PackageSource::Apt
        }
        async fn search(&self, query: &str) -> Result<Vec<PackageInfo>> {
            self.record(format!("search {query}"))?;
            Ok(Vec::new())
        }
        async fn install(&self, name: &str) -> Result<()> {
            self.record(format!("install {name}"))
        }
        async fn remove(&self, name: &str) -> Result<()> {
            self.record(format!("remove {name}"))
        }
        async fn list_installed(&self) -> Result<Vec<PackageInfo>> {
            self.record("list".into())?;
            Ok(Vec::new())
        }
        async fn info(&self, name: &str) -> Result<PackageInfo> {
            Err(TyphonError::package(name.to_owned()))
        }
        async fn updates(&self) -> Result<Vec<PackageInfo>> {
            self.record("updates".into())?;
            Ok(Vec::new())
        }
        async fn update_all(&self) -> Result<()> {
            self.record("update".into())
        }
    }

    pub(crate) struct Rule(pub(crate) bool);

    #[async_trait]
    impl Authorizer for Rule {
        async fn check(&self, _sender: &str, action: &str) -> Result<()> {
            if self.0 {
                Ok(())
            } else {
                Err(TyphonError::PermissionDenied(action.to_owned()))
            }
        }
    }

    fn service(mock: &Mock, allow: bool) -> PackageService {
        PackageService::new(vec![Box::new(mock.clone())], Box::new(Rule(allow)))
    }

    #[tokio::test]
    async fn updating_needs_permission_and_reports_failures() {
        let mock = Mock::default();
        assert!(service(&mock, false).upgrade(":1.5").await.is_err());
        assert!(mock.calls.lock().unwrap().is_empty());
        service(&mock, true).upgrade(":1.5").await.unwrap();
        assert_eq!(*mock.calls.lock().unwrap(), ["update"]);
        let broken = Mock {
            broken: true,
            ..Mock::default()
        };
        assert!(service(&broken, true).upgrade(":1.5").await.is_err());
        assert!(service(&broken, true).list_updates().await.is_err());
    }

    #[tokio::test]
    async fn a_refused_caller_changes_nothing() {
        let mock = Mock::default();
        let result = service(&mock, false)
            .change(":1.5", "apt:htop", auth::INSTALL)
            .await;
        assert!(matches!(result, Err(fdo::Error::AccessDenied(_))));
        assert!(mock.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_allowed_caller_reaches_the_backend() {
        let mock = Mock::default();
        let service = service(&mock, true);
        service.change(":1.5", "htop", auth::INSTALL).await.unwrap();
        service
            .change(":1.5", "apt:htop", auth::REMOVE)
            .await
            .unwrap();
        assert_eq!(*mock.calls.lock().unwrap(), ["install htop", "remove htop"]);
    }

    #[tokio::test]
    async fn bad_ids_and_missing_backends_are_refused() {
        let mock = Mock::default();
        let service = service(&mock, true);
        let option = service.change(":1.5", "apt:-y", auth::INSTALL).await;
        assert!(matches!(option, Err(fdo::Error::InvalidArgs(_))));
        let flatpak = service
            .change(":1.5", "org.gnome.Calculator", auth::INSTALL)
            .await;
        assert!(matches!(flatpak, Err(fdo::Error::NotSupported(_))));
        assert!(mock.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_error_shows_only_when_every_backend_fails() {
        let broken = Mock {
            broken: true,
            ..Mock::default()
        };
        assert!(service(&broken, true).collect(None).await.is_err());
        let both = PackageService::new(
            vec![Box::new(broken), Box::new(Mock::default())],
            Box::new(Rule(true)),
        );
        assert!(both.collect(Some("ab")).await.is_ok());
    }
}
