# Typhon core

System pieces that run on top of the Debian forky / GNOME 51 base of Typhon Linux.

| Folder | What it is | Installed to |
|---|---|---|
| `rust/` | Rust workspace for every Typhon binary: `daemons/` (`macos-power-daemon`, `mac-titlebars-guard`) and `services/` (tyhelp-core, typhon-bootgen, typhon-pkg-engine, typhon-airdrop-byhand and the unfinished `typhon` CLI and pkgd) | `/usr/libexec/typhon/` (package `typhon-desktop`) |
| `window-frames/` | GTK4 X11 frame helper with macOS-style window controls, patched from GNOME Mutter 51.0 `src/frames` | `/usr/libexec/typhon/mutter-x11-frames-macos` |
| `config/systemd/user/` | systemd user units that start the services above | `/usr/lib/systemd/user/` |
| `desktop/` | GNOME Shell extensions, cursor and shell themes (see `desktop/LICENSES.md`) | `/usr/share/gnome-shell/extensions/`, `/usr/share/icons/`, `/usr/share/themes/` |
| `packaging/typhon-desktop/` | Debian packaging that builds and installs all of the above | `typhon-desktop_*.deb` |
| `config/environment.d/` | Shell overlay environment | `~/.config/environment.d/` |
| `share/typhon/airdrop-byhand/` | Hand-gesture camera script for ShareByHand | `~/.local/share/typhon/` |
| `build-info/` | Kernel, boot and package lists of the 1.0.0 build | reference only |

Not in git: compiled binaries, Rust `target/`, and the MediaPipe `hand_landmarker.task` model (download it from Google MediaPipe).

## Build

```bash
cd rust && cargo build --release
sudo apt-get install build-essential pkg-config libgtk-4-dev gsettings-desktop-schemas-dev libx11-dev libxfixes-dev libxi-dev
sh window-frames/build.sh
```

## Licenses

`window-frames/upstream/`, `window-frames/patched/` and the `meta-*.c` files are derived from GNOME Mutter and stay under **GPL-2.0-or-later**. The rest of this folder follows the repository's MIT license.

## ISO build (`build/`)

`build/scripts/build-typhon-iso.sh` builds the live ISO from the running system (run with sudo from inside `core/build`). It takes its binaries from `rust/target/release`, so build the workspace first. The Plymouth theme images (about 300 MB) are not in git; put them in `build/plymouth/typhon-boot/` before building.
