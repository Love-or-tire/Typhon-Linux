use typhon_common::Result;
use zbus::Connection;

/// D-Bus client for communicating with typhon-pkgd
pub struct PackagesClient {
    connection: Connection,
}

impl PackagesClient {
    pub async fn new() -> Result<Self> {
        let connection = Connection::system()
            .await
            .map_err(|e| typhon_common::TyphonError::dbus(format!("Failed to connect to system bus: {}", e)))?;

        Ok(Self { connection })
    }

    // TODO: Add proxy methods for each D-Bus method (Search, Install, Remove, etc.)
}
