//! polkit check of the D-Bus caller.
//!
//! PackageKit and flatpak see requests from this service as coming from root, so without this
//! check any local user could install or remove software.

use async_trait::async_trait;
use std::collections::HashMap;
use typhon_common::{Result, TyphonError};
use zbus::zvariant::Value;
use zbus::Connection;

pub const INSTALL: &str = "io.typhon.packages.install";
pub const REMOVE: &str = "io.typhon.packages.remove";
pub const UPDATE: &str = "io.typhon.packages.update";

const ALLOW_USER_INTERACTION: u32 = 1;

#[async_trait]
pub trait Authorizer: Send + Sync {
    /// Succeeds only if the owner of the bus name `sender` may perform `action`.
    async fn check(&self, sender: &str, action: &str) -> Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.PolicyKit1.Authority",
    default_service = "org.freedesktop.PolicyKit1",
    default_path = "/org/freedesktop/PolicyKit1/Authority"
)]
trait Authority {
    #[allow(clippy::type_complexity)]
    fn check_authorization(
        &self,
        subject: &(&str, HashMap<&str, Value<'_>>),
        action_id: &str,
        details: HashMap<&str, &str>,
        flags: u32,
        cancellation_id: &str,
    ) -> zbus::Result<(bool, bool, HashMap<String, String>)>;
}

pub struct Polkit {
    connection: Connection,
}

impl Polkit {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }
}

#[async_trait]
impl Authorizer for Polkit {
    async fn check(&self, sender: &str, action: &str) -> Result<()> {
        let fail = |e: zbus::Error| TyphonError::PermissionDenied(format!("polkit: {e}"));
        let authority = AuthorityProxy::new(&self.connection).await.map_err(fail)?;
        let subject = (
            "system-bus-name",
            HashMap::from([("name", Value::from(sender))]),
        );
        let (authorized, _, _) = authority
            .check_authorization(&subject, action, HashMap::new(), ALLOW_USER_INTERACTION, "")
            .await
            .map_err(fail)?;
        if authorized {
            Ok(())
        } else {
            Err(TyphonError::PermissionDenied(action.to_owned()))
        }
    }
}
