//! Package backend implementations
//!
//! Each backend handles a specific package source:
//! - flatpak: Flathub via libflatpak or flatpak CLI
//! - apt: Debian/Ubuntu packages via PackageKit D-Bus
//! - appimage: AppImage files and automatic updates (zsync)
//! - android: Waydroid container integration
//! - windows: Bottles (Flatpak) or Wine + bwrap
//! - snap: snapd REST API (disabled by default)

pub mod flatpak {
    // TODO: implement Flatpak backend
}

pub mod apt {
    // TODO: implement APT backend via PackageKit
}

pub mod appimage {
    // TODO: implement AppImage backend
}

pub mod android {
    // TODO: implement Android/Waydroid backend
}

pub mod windows {
    // TODO: implement Windows exe/MSI backend
}

pub mod snap {
    // TODO: implement Snap backend (disabled by default)
}
