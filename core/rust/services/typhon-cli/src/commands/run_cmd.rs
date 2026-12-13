use crate::appimage::{self, AppImages};
use std::os::unix::process::CommandExt;
use std::process::Command;
use typhon_common::{Result, TyphonError};
use typhon_dbus::{PackageRef, PackageSource};

/// Replaces this process with the application. Never through a shell.
pub async fn run(package: String) -> Result<()> {
    let error = if appimage::is_appimage(&package) {
        Command::new(AppImages::for_current_user()?.installed(&package)?).exec()
    } else {
        let package = PackageRef::parse(&package).map_err(TyphonError::InvalidArgument)?;
        if package.source != PackageSource::Flatpak {
            return Err(TyphonError::package(
                "`typhon run` starts Flatpak apps and AppImages",
            ));
        }
        Command::new("flatpak")
            .args(["run", "--", &package.name])
            .exec()
    };
    Err(error.into())
}
