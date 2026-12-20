# Typhon Linux

<p align="center">
  <a href="https://typhon-linux.typhon-linux-1.workers.dev/">
    <img src="https://img.shields.io/badge/%E2%AC%87%EF%B8%8F_DOWNLOAD-CLICK_HERE_TO_GET_TYPHON-ff1744?style=for-the-badge&labelColor=7a0016" alt="Download Typhon Linux" height="56">
  </a>
</p>

<p align="center">
  <b><a href="https://typhon-linux.typhon-linux-1.workers.dev/">&rarr; Download the ISO as one file &larr;</a></b><br>
  <sub>ISO 1.76 GiB &middot; AMD64 &middot; one resumable file &middot; free, no account &middot; served by Cloudflare &middot; <a href="https://github.com/Love-or-tire/Typhon-Linux/releases/tag/v1.1.1">release notes on GitHub</a></sub>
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

1.1.1 (light) is the 1.0.0 system with the whole Typhon desktop built in: the Dynamic Island in place of the
clock, macOS window buttons for every app, Dash to Dock, Share ByHand from the right-click menu,
the WhiteSur theme and Vietnamese typing (Unikey) ready.

**New in 1.1.1** (desktop installer and the light ISO): fingerprint for sudo, the lock screen and polkit with the island's green tick;
passkeys in Chrome unlocked by the fingerprint (Typhon Hello, see [docs/FINGERPRINT-PASSKEYS.md](docs/FINGERPRINT-PASSKEYS.md));
the Dynamic Island daemon ships in the ISO (no warning triangle on first boot); the green traffic-light button does the window tiling itself, so Tiling Shell is gone; notifications over full-screen video come down whole while the top bar stays up; Share ByHand in YouTube's right-click menu.

The ISO is too big for a GitHub release asset (2 GiB cap), so it lives on Cloudflare as one file; the [Releases page](https://github.com/Love-or-tire/Typhon-Linux/releases/tag/v1.1.1) has the notes, `SHA256SUMS` and the desktop installer.

| Route | What you get |
|---|---|
| [**Download page**](https://typhon-linux.typhon-linux-1.workers.dev/) | The whole 1.76 GiB ISO as one resumable download |
| [Direct link](https://typhon-linux.typhon-linux-1.workers.dev/iso) | The same file, for `curl -C -`, `wget -c` or a download manager |
| [Releases page](https://github.com/Love-or-tire/Typhon-Linux/releases/tag/v1.1.1) | Release notes, `SHA256SUMS`, the one-line desktop installer |
| [USB installer page](https://love-or-tire.github.io/Typhon-Linux/install.html) | Guided one-line scripts for Windows and Linux/macOS |

```
file    typhon-1.1.1-lite-amd64.iso
size    1,886,976,000 bytes (1.76 GiB)
sha256  7e617b20fb58642aeca83806d6611bc9fe29b351db6575d4e8813c57700fd1ca
```

Download and check it before you boot:

```bash
curl -fL -C - -o typhon-1.1.1-lite-amd64.iso https://typhon-linux.typhon-linux-1.workers.dev/iso
echo "7e617b20fb58642aeca83806d6611bc9fe29b351db6575d4e8813c57700fd1ca  typhon-1.1.1-lite-amd64.iso" | sha256sum -c
```

1.1.1 is not GPG-signed; the 1.0.0 release still is.

### One command: the whole setup of this machine (desktop, look and apps)

**Everything in two lines** (the look, then every app, including the Typhon Office Electron apps rebuilt from source):

```bash
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/i | sudo bash
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/a | sudo bash
```

The first sets up the desktop, Dynamic Island, fingerprint and passkeys. The second pulls Zalo, Zoom, Antigravity and the Dynamic Island daemon, then every apt tool, Ghidra, jadx, Claude Code, asar, nuclei and the Typhon Office apps (Word, Excel, PowerPoint: the source is fetched and `npm install` builds the Electron app, so it looks and behaves exactly as on the original machine). Details of each part follow.

On Ubuntu 26.04 / 26.10 with GNOME, or right after installing the Typhon ISO, run:

```bash
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/i | sudo bash
```

It asks for sudo once and sets up the same system the project is developed on:

| Part | What you get |
|---|---|
| Look and feel | Dynamic Island clock and system monitor, one set of macOS traffic lights for every app, Dash to Dock, WhiteSur theme and icons, wallpapers, Jade-Amethyst terminal with zsh, GTK styling for your account (old files kept as `*.before-typhon`) |
| Settings and Help | One Typhon Settings app, Help merged into stock Yelp, one-click GRUB repair from the boot menu |
| Apps | Every package in [`typhon-apps.list`](core/build/packages/typhon-apps.list) (59 apps), Google Chrome with Share ByHand in the right-click menu (YouTube included) and uBlock, Claude Desktop, and the Typhon tools: image editor, lock (Super+L), emoji picker (Ctrl+Alt+Space) |
| Sign-in | Fingerprint for sudo, polkit and the lock screen with the island's green tick, and passkeys in Chrome unlocked by the fingerprint ([how it works](docs/FINGERPRINT-PASSKEYS.md)) |

**Extra apps, fetched from their official sources** (nothing of yours is uploaded, only the recipes): command-line tools (`typhon-tools.list`), Ghidra and jadx (SHA-256 checked), Claude Code, asar, nuclei, and Typhon Office (Electron).

```bash
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/x | sudo bash
```

Pass names to pick some (`... | sudo bash -s -- jadx tools`; the names are `tools`, `ghidra`, `jadx`, `claude`, `asar`, `nuclei`, `office`); `--undo` removes them.

**Everything else in one command**: Zalo, Zoom, Antigravity and the Dynamic Island daemon (program files only, SHA-256 checked, from this repository's `apps-v1` release), then the apt tools, Ghidra, jadx, Claude Code, asar, nuclei and Typhon Office:

```bash
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/a | sudo bash
```

Pick some with `... | sudo bash -s -- zalo zoom antigravity isle extras`; `--undo` removes them and leaves your accounts and settings alone.

Options (add after `bash`, for example `| sudo bash -s -- --no-apps`):

| Option | Effect |
|---|---|
| `--no-apps` | The desktop and look only |
| `--apps-only` | Only the apps (the desktop is already there, as on the Typhon ISO) |
| `--undo` | Brings back the stock Ubuntu Dock and desktop icons |

The stock Ubuntu Dock and desktop icons are moved aside, not removed, and every change keeps `apt` working.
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

### Desktop and system settings

| macOS-inspired desktop | Windows-friendly settings | Bootloader and recovery |
| :---: | :---: | :---: |
| ![Typhon Linux desktop](assets/typhon-desktop.png) | ![Typhon Linux settings](assets/typhon-settings.png) | ![Typhon GRUB menu](assets/typhon-grub.png) |

### Touchless transfer and terminal

| Share ByHand live demo | Jade-Amethyst terminal |
| :---: | :---: |
| ![Share ByHand touchless transfer demonstration](assets/share-byhand-fx-demo.gif) | ![Typhon Linux terminal](assets/typhon-terminal.png) |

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
| `scripts/typhon-flash-usb.ps1` | Windows: download, verify, flash to a USB drive |
| `scripts/typhon-flash-usb.sh` | Linux/macOS equivalent (`dd`) |
| `install.html` | Guided installer page with copyable commands |
| `survey.html`, `survey/` | Email-verified UX survey and its Firestore rules |
| `bot/` | GitHub issue/discussion support bot and its bilingual KB |
| `.github/workflows/release-iso.yml` | Re-publishes the ISO as release parts or a workflow artifact |
| `.github/workflows/support-bot.yml` | Runs the support bot on new issues and discussions |
| `manifest.json` | OTA metadata: version, size, hash, download routes |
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