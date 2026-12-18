//! TyHelp system service (docs/RUST-PLAN.md H1). Started by D-Bus; the UI never runs as root.

mod diagnose;
mod repair;
mod service;

use typhon_common::{init_logging, Result, TyphonError};

#[tokio::main]
async fn main() -> Result<()> {
    init_logging("tyhelpd");
    let dbus = |e: zbus::Error| TyphonError::dbus(e.to_string());
    let help = service::Help {
        authority: service::Authority::Polkit,
    };
    let _connection = zbus::connection::Builder::system()
        .map_err(dbus)?
        .name("io.typhon.Help1")
        .map_err(dbus)?
        .serve_at("/io/typhon/Help1", help)
        .map_err(dbus)?
        .build()
        .await
        .map_err(dbus)?;
    std::future::pending().await
}
