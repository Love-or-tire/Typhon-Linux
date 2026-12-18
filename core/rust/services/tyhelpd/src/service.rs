//! `io.typhon.Help1` on the system bus.

use crate::{diagnose, repair::Repair};
use std::collections::HashMap;
use zbus::{fdo, message::Header, zvariant::Value, Connection};

/// Decides whether the caller of a method may run a polkit action.
#[derive(Clone, Copy)]
pub enum Authority {
    Polkit,
    #[cfg(test)]
    DenyAll,
}

impl Authority {
    async fn allows(
        self,
        bus: &Connection,
        sender: Option<&str>,
        action: &str,
    ) -> fdo::Result<bool> {
        match self {
            #[cfg(test)]
            Authority::DenyAll => Ok(false),
            Authority::Polkit => {
                let sender = sender.ok_or_else(|| fdo::Error::AccessDenied("no sender".into()))?;
                let subject = (
                    "system-bus-name",
                    HashMap::from([("name", Value::from(sender))]),
                );
                let details: HashMap<&str, &str> = HashMap::new();
                // 1 = AllowUserInteraction: polkit may ask for the password.
                let reply = bus
                    .call_method(
                        Some("org.freedesktop.PolicyKit1"),
                        "/org/freedesktop/PolicyKit1/Authority",
                        Some("org.freedesktop.PolicyKit1.Authority"),
                        "CheckAuthorization",
                        &(subject, action, details, 1u32, ""),
                    )
                    .await?;
                let (authorized, _, _): (bool, bool, HashMap<String, String>) =
                    reply.body().deserialize()?;
                Ok(authorized)
            }
        }
    }
}

pub struct Help {
    pub authority: Authority,
}

async fn run_steps(repair: Repair) -> (i32, String) {
    let mut log = String::new();
    for step in repair.steps() {
        let output = tokio::process::Command::new(step[0])
            .args(&step[1..])
            .env("DEBIAN_FRONTEND", "noninteractive")
            .stdin(std::process::Stdio::null())
            .output()
            .await;
        match output {
            Ok(out) => {
                log.push_str(&String::from_utf8_lossy(&out.stdout));
                log.push_str(&String::from_utf8_lossy(&out.stderr));
                if !out.status.success() {
                    return (out.status.code().unwrap_or(1), log);
                }
            }
            Err(e) => {
                log.push_str(&format!("{}: {e}\n", step[0]));
                return (127, log);
            }
        }
    }
    (0, log)
}

#[zbus::interface(name = "io.typhon.Help1")]
impl Help {
    /// The health report as JSON.
    async fn diagnose(&self) -> fdo::Result<String> {
        let report = tokio::task::spawn_blocking(diagnose::run)
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        serde_json::to_string(&report).map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    /// Runs one repair after a polkit check. Returns the exit code and the output.
    async fn repair(
        &self,
        name: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> fdo::Result<(i32, String)> {
        let repair = Repair::parse(name)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("unknown repair: {name}")))?;
        let sender = header.sender().map(|s| s.as_str());
        if !self
            .authority
            .allows(bus, sender, repair.action_id())
            .await?
        {
            return Err(fdo::Error::AccessDenied(repair.action_id().into()));
        }
        tracing::info!("repair: {}", repair.name());
        Ok(run_steps(repair).await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::{connection::Builder, Guid};

    /// A client and a server joined by a socket pair; no bus daemon is needed.
    async fn pair() -> (Connection, Connection) {
        let (a, b) = tokio::net::UnixStream::pair().unwrap();
        let help = Help {
            authority: Authority::DenyAll,
        };
        let server = Builder::unix_stream(a)
            .server(Guid::generate())
            .unwrap()
            .p2p()
            .serve_at("/io/typhon/Help1", help)
            .unwrap()
            .build();
        let client = Builder::unix_stream(b).p2p().build();
        let (server, client) = tokio::join!(server, client);
        (server.unwrap(), client.unwrap())
    }

    async fn error_name(client: &Connection, repair: &str) -> String {
        let reply = client
            .call_method(
                None::<&str>,
                "/io/typhon/Help1",
                Some("io.typhon.Help1"),
                "Repair",
                &(repair),
            )
            .await;
        match reply {
            Err(zbus::Error::MethodError(name, _, _)) => name.to_string(),
            other => panic!("expected a D-Bus error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn refuses_unknown_and_unauthorised_repairs() {
        let (_server, client) = pair().await;
        assert_eq!(
            error_name(&client, "rm -rf /").await,
            "org.freedesktop.DBus.Error.InvalidArgs"
        );
        assert_eq!(
            error_name(&client, "cleanup").await,
            "org.freedesktop.DBus.Error.AccessDenied"
        );
    }
}
