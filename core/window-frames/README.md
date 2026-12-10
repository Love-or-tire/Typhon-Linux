# Native frame controls prototype

Source: GNOME/mutter tag 51.0, src/frames. Installed Ubuntu package is 51.0-1ubuntu3; Ubuntu downstream changes have not yet been compared.

native-controls.patch embeds traffic-light styling and left control layout into the GTK4 X11 frame helper. This affects X11 frames only. It does not implement Wayland server decorations or remove application-painted titlebars.

Status: the user service runs the project-local `mutter-x11-frames-macos`, outside package-managed paths. System package updates do not overwrite the active helper. Claude's fail-closed ASAR updater is installed root-owned and watched on both the resources directory and `app.asar`; it changes the archive only when the exact unique marker is present. Antigravity has a separate user watcher for its versioned app bundle.

Install build tools: sudo apt-get install build-essential pkg-config libgtk-4-dev gsettings-desktop-schemas-dev libx11-dev libxfixes-dev libxi-dev
Then: sh build.sh

The active user service points to the project-local helper. Keep the source, patch, and helper together; rebuild from the installed Mutter source when changing the Mutter major version. Keep `reapply_claude_titlebar.py` and its systemd unit templates aligned. No kernel changes are used.
