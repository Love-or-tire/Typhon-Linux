# Typhon Linux

<p align="center">
  <a href="https://typhon-linux.typhon-linux-1.workers.dev/">
    <img src="https://img.shields.io/badge/%E2%AC%87%EF%B8%8F_DOWNLOAD-CLICK_HERE_TO_GET_TYPHON-ff1744?style=for-the-badge&labelColor=7a0016" alt="Download Typhon Linux" height="56">
  </a>
</p>

<p align="center">
  <b><a href="https://typhon-linux.typhon-linux-1.workers.dev/">&rarr; Download the ISO as one file &larr;</a></b><br>
  <sub>ISO 1.78 GiB &middot; AMD64 &middot; one resumable file &middot; free, no account &middot; served by Cloudflare &middot; <a href="https://github.com/Love-or-tire/Typhon-Linux/releases/tag/v1.1.1">release notes on GitHub</a></sub>
</p>

**Typhon Linux** is an early-stage desktop Linux OS project working toward a **Rust-based system core**. The goal is to make Linux more approachable for everyday users with familiar desktop workflows, one-click app management, and built-in recovery tools.

Author and upstream maintainer: **Love-or-tire** · MIT licensed · [Brand policy](BRANDING.md) · [Credits](CREDITS.md)

This repository is the community development home for Typhon Linux, alongside its release and OTA metadata, USB installation tools, support bot and product media. Contributions are welcome.

[![Discord](https://img.shields.io/badge/Discord-Typhon%20Linux-5865F2?logo=discord&logoColor=white)](https://discord.gg/gByYt5QZF4)
[![Contributions welcome](https://img.shields.io/badge/Contributions-welcome-brightgreen)](CONTRIBUTING.md)
[![Release](https://img.shields.io/badge/Release-v1.1.1-crimson)](https://github.com/Love-or-tire/Typhon-Linux/releases/tag/v1.1.1)
[![License](https://img.shields.io/badge/License-MIT-blue)](LICENSE)

---

## ⬇ Download 1.1.1 (light)

### [**▶ Download the ISO (one file) &rarr;**](https://typhon-linux.typhon-linux-1.workers.dev/)

1.1.1 (light) ships a fast, lightweight base OS with the whole Typhon desktop built in: the Dynamic Island in place of the
clock (with uranium-green CPU/RAM/temperature readout), macOS traffic-light window buttons and smooth rounded corners for every app, Dash to Dock, Share ByHand,
the WhiteSur theme and Vietnamese typing (Unikey) ready. Live session user: `typhon` · default `sudo` / lock password: `2006`.

**New in 1.1.1** (light ISO & 1-command installer): fixed Wayland window-corner offscreen repaint so typing and clicks update immediately in every app; fingerprint for `sudo`, lock screen and polkit with the Dynamic Island green tick;
passkeys in Chrome unlocked by the fingerprint (Typhon Hello, see [docs/FINGERPRINT-PASSKEYS.md](docs/FINGERPRINT-PASSKEYS.md));
the Dynamic Island daemon (`isled`) ships inside the ISO; the green traffic-light button handles window tiling directly; and **one short terminal command** (`sudo typhon-install`) pulls every desktop, developer and Electron app from GitHub with zero personal data included.

The ISO is too big for a GitHub release asset (2 GiB cap), so it lives on Cloudflare as one file; the [Releases page](https://github.com/Love-or-tire/Typhon-Linux/releases/tag/v1.1.1) has the notes, `SHA256SUMS` and the desktop installer.

| Route | What you get |
|---|---|
| [**Download page**](https://typhon-linux.typhon-linux-1.workers.dev/) | The whole 1.78 GiB ISO as one resumable download |
| [Direct link](https://typhon-linux.typhon-linux-1.workers.dev/iso) | The same file, for `curl -C -`, `wget -c` or a download manager |
| [Releases page](https://github.com/Love-or-tire/Typhon-Linux/releases/tag/v1.1.1) | Release notes, `SHA256SUMS`, the one-line desktop installer |
| [USB installer page](https://love-or-tire.github.io/Typhon-Linux/install.html) | Guided one-line scripts for Windows and Linux/macOS |

```
file    typhon-1.1.1-lite-amd64.iso
size    1,906,126,848 bytes (1.78 GiB)
sha256  e8dbccb2e1d551248da6d321e0768c7671181885990315c9ce70fca29f01114e
live    user: typhon  |  sudo password: 2006
```

Download and check it before you boot:

```bash
curl -fL -C - -o typhon-1.1.1-lite-amd64.iso https://typhon-linux.typhon-linux-1.workers.dev/iso
echo "e8dbccb2e1d551248da6d321e0768c7671181885990315c9ce70fca29f01114e  typhon-1.1.1-lite-amd64.iso" | sha256sum -c
```

1.1.1 is not GPG-signed; the 1.0.0 release still is.

### One short command: every app, Electron suite & UI config (zero personal data)

The ISO stays light (`1.78 GiB`) so it downloads and flashes quickly. Right after installing (or in the live session, `sudo` password `2006`), run **one short command** in Terminal to pull every app, Electron app and Wayland/GPU UI configuration from GitHub:

```bash
sudo typhon-install
```

Or run the universal one-liner anywhere (works both on the Typhon ISO and on a fresh Ubuntu 26.04 / 26.10 GNOME install — if the Typhon desktop layer is not installed yet, it installs the desktop look first and then every app):

```bash
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/a | sudo bash
```

What this single command installs (clean program files & open-source recipes only — **no personal accounts, cookies or `~/.config` user data**):

| Part | Installed path & what you get |
|---|---|
| Desktop & UI configs | Dynamic Island (`sharebyhand@typhon.os` + `/usr/local/bin/isled`), macOS traffic lights (`typhon-window-controls@typhon.os`), rounded corners & dock zoom (`typhon-user-theme@typhon.os`), uranium-green system monitor, WhiteSur theme/icons, Sequoia wallpaper, Jade-Amethyst Ptyxis + `zsh`, GTK 3/4 + `chrome-flags.conf` & `electron-flags.conf` (`~/.config/`) |
| Electron apps | **Typhon Office** — Word, Excel, PowerPoint (`/opt/typhon-office`, built from [`apps/typhon-office`](apps/typhon-office)); **Antigravity** (`/opt/antigravity`); **Zalo & Zalo 2** (`/opt/zalo`); **Claude Desktop** (`/usr/lib/claude-desktop`) |
| Browsers, meetings & web apps | **Google Chrome** (`/opt/google/chrome`) preloaded with Share ByHand & uBlock Lite, standalone AdBlock **Facebook** & **Otter.ai** launchers (`/usr/share/applications/`), and **Zoom** (`/opt/zoom`) |
| Security, reverse engineering & CLI | **Ghidra** (`/opt/ghidra`), **jadx** (`/opt/jadx`), **Claude Code CLI**, `@electron/asar` (`/usr/local/bin/asar`), `nuclei` (`/usr/local/bin/nuclei`), plus 100+ packages across [`typhon-apps.list`](core/build/packages/typhon-apps.list) and [`typhon-tools.list`](core/build/packages/typhon-tools.list) (Wireshark, Nmap, Hashcat, VLC, Remmina, Kvantum, QEMU/KVM, Rust, Go, Node.js, JDK 25…) |
| Sign-in & recovery | Fingerprint for `sudo`, polkit and lock screen with the Dynamic Island green tick, Typhon Hello passkeys (`/usr/local/bin/typhon-hello`), patched GNOME Settings & Yelp Help, and GRUB 1-click boot repair (`/usr/libexec/typhon/boot-repair`) |

Need only a subset? Use the modular routes:

```bash
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/i | sudo bash   # Desktop + base apps only (--no-apps for look only)
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/x | sudo bash   # Extras only (tools ghidra jadx claude asar nuclei office webapps)
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/a | sudo bash -s -- zalo zoom antigravity office
```

Pass `--undo` to any installer script to remove what it added while leaving your personal data in `~/.config` untouched.
Enroll a finger first in Settings → System → Users if you want the fingerprint part to do something.

An 8 GB or larger USB drive is required. Writing the image erases that drive.

---

## Help Build Typhon Linux

Typhon Linux is under active development. Help improve its Rust system core, architecture, system tools, package management, recovery, and OTA updates.

Read the [contribution guide](CONTRIBUTING.md), browse [open issues](https://github.com/Love-or-tire/Typhon-Linux/issues), or open an issue to propose an area of work before starting a large change.

---

## See Typhon Linux in Action

These are recordings and screenshots from the project, not mockups. Start with the boot sequence or the installation walkthrough:

| Boot sequence | Installation walkthrough |
| :---: | :---: |
| [Watch the Typhon Linux boot video](assets/typhon-boot-preview.webm) | [![Watch the installation and desktop walkthrough](assets/typhon-desktop.png)](assets/typhon-guide-en.webm) |

### Live virtual-machine screenshots (Typhon Linux 1.1.1 light ISO)

Every screenshot below is captured directly from booting `typhon-1.1.1-lite-amd64.iso` inside a QEMU/KVM virtual machine:

| Typhon 1.1.1 desktop (Dynamic Island & Dock) | System Settings with macOS traffic lights | Live ISO GRUB boot menu |
| :---: | :---: | :---: |
| ![Typhon Linux 1.1.1 desktop in VM](assets/typhon-desktop.png) | ![Typhon Linux 1.1.1 Settings in VM](assets/typhon-settings.png) | ![Typhon 1.1.1 GRUB menu in VM](assets/typhon-grub.png) |

### Touchless transfer and Jade-Amethyst terminal

| Share ByHand live demo | Jade-Amethyst terminal (`sudo` green tick & `sudo typhon-install`) |
| :---: | :---: |
| ![Share ByHand touchless transfer demonstration](assets/share-byhand-fx-demo.gif) | ![Typhon Linux 1.1.1 terminal in VM](assets/typhon-terminal.png) |

---

## What Makes Typhon Linux Different

- **Familiar for macOS & Windows Switchers**: Frosted glass dock, macOS traffic-light window controls, `Super + I` Settings shortcut (with Windows-style 1-click app uninstall), pure-red accent, **Jade-Amethyst Terminal**, and **Dynamic Island** (retains the last 99 messaging/browser notifications and clears screenshot toasts after 15 seconds).
- **1-Click Apps & Direct `.exe` Support**: Install or remove software visually with **Typhon Center**; double-click `.exe` / `.msi` installers to run them with Wine, each in its own prefix. Files are **not** scanned for malware and Wine is not a sandbox, so only run installers you trust.
- **`typhon` Rust CLI (in development)**: `install`, `remove`, `search`, `run`, `update`, `doctor`, `fix` and `info` are planned; today each one reports that it is not implemented yet.
- **Share ByHand (Phone ↔ PC · PC ↔ Phone · PC ↔ PC · Phone ↔ Phone)**: Touchless hand-gesture transfer. No home-screen app icon on Android (lives in the Share Sheet and Quick Settings), per-device `pair_key` isolation, and a zero-text **Red → Purple → Red** edge-glow language. It stays silent on networks marked public (`nmcli connection modify "<network>" connection.zone public`).
- **Built-In AdBlock Chrome & TyHelp Recovery**: Pre-configured auto-updating adblock Chromium, plus **TyHelp** 1-click repair and GRUB Root Recovery Mode.
- **Automatic error reports (on by default)**: turn them off with the privacy switch in **TyHelp**. The source of the report sender is not in this repository yet.
- **Multilingual Support**: English is the default, with multiple language options.

---

## Repository map

| Path | Purpose |
|---|---|
| `apps/typhon-office/` | Typhon Office (Electron Word, Excel, PowerPoint) clean source |
| `apps/gnome-control-center-typhon/`, `apps/yelp-typhon/`, `apps/typhon-tools/` | Patched GNOME Settings & Help sources and desktop utilities |
| `core/` | Desktop extensions, themes, Share ByHand, Typhon Hello passkeys, GRUB repair & Rust services |
| `scripts/typhon-install-apps.sh`, `scripts/typhon-install-extras.sh`, `scripts/typhon-install.sh` | 1-command installers for the desktop, Electron apps and developer tools |
| `scripts/typhon-build-lite-ubuntu.sh`, `scripts/typhon-r2-upload.py` | Reproducible light ISO builder (Ubuntu 26.04 base) and Cloudflare R2 uploader |
| `scripts/typhon-flash-usb.ps1`, `scripts/typhon-flash-usb.sh` | Windows, Linux and macOS automated download, SHA-256 verification and USB flashers |
| `install.html` | Guided Cloudflare ISO & 1-command setup page |
| `survey.html`, `survey/` | Email-verified UX survey and its Firestore rules |
| `bot/` | GitHub issue/discussion support bot and its bilingual KB |
| `manifest.json` | OTA & Cloudflare Worker metadata: version, size, SHA-256, download routes |
| `typhon-release-key.gpg` | Public key that signs release artifacts |

### Support bot

The bot answers issues and discussions from `bot/kb.json` (12 topics, English and Vietnamese). It replies in the language of the question, never answers the maintainer, and turns anything without a KB hit into a ticket instead of guessing.

---

## Community & Contributions

- **Contribute code:** [contribution guide](CONTRIBUTING.md) and [open issues](https://github.com/Love-or-tire/Typhon-Linux/issues).
- **Support bot data:** the authoritative copy of the bilingual answers lives in the maintainer's Google Sheet and is exported to `bot/kb.json`.
- **Official Discord**: [Typhon Linux Discord](https://discord.gg/gByYt5QZF4)
- **User Experience Survey**: Invite-only; the link is shared directly with selected testers. See [Firebase setup](survey/SURVEY_SETUP.md) before deploying it anywhere.
- **OTA Manifest**: [manifest.json](manifest.json) · **GPG Signing Key**: [typhon-release-key.gpg](typhon-release-key.gpg)

---

## License and attribution 👁️

Copyright (c) 2026 **Love-or-tire** — the author and upstream maintainer of Typhon Linux. Original code is released under the [MIT License](LICENSE): you may copy, study, modify and redistribute it, commercially included, as long as the copyright notice travels with the copies.

The **Typhon name, logo, artwork and official boot effects are reserved** and are not granted by MIT. If you publish a fork or a modified build:

1. use your own name, logo and boot visuals;
2. keep the MIT notice for the code you reused;
3. state clearly that your build is unofficial, based on Typhon Linux by Love-or-tire, and not endorsed by the author;
4. do not publish under the Typhon name, the official URLs or the official Discord.

The full rule, including the exact attribution wording to copy, is in [BRANDING.md](BRANDING.md). Third-party components keep their own licenses — see [THIRD-PARTY.md](THIRD-PARTY.md) and [CREDITS.md](CREDITS.md).

Unofficial builds are not verified or supported by the project and are used at your own risk.

![I'm watching — animated ASCII Typhon license eye](assets/license-eye.gif)