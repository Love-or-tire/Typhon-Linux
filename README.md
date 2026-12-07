# Typhon Linux

**Typhon Linux** is an early-stage desktop Linux OS project working toward a **Rust-based system core**. The goal is to make Linux more approachable for everyday users with familiar desktop workflows, one-click app management, and built-in recovery tools.

This repository is the community development home for Typhon Linux, alongside its release and OTA metadata, USB installation tools, and product media. Contributions are welcome to improve the Rust system core, build tooling, and desktop components.

[![Discord](https://img.shields.io/badge/Discord-Typhon%20Linux-5865F2?logo=discord&logoColor=white)](https://discord.gg/gByYt5QZF4)
[![Contributions welcome](https://img.shields.io/badge/Contributions-welcome-brightgreen)](CONTRIBUTING.md)
[![Release](https://img.shields.io/badge/Release-v1.0.0-crimson)](https://github.com/Love-or-tire/Typhon-linux-updates/releases/tag/v1.0.0)

---

## Help Build Typhon Linux

Typhon Linux is under active development. Help improve its Rust system core, architecture, system tools, package management, recovery, and OTA updates.

Read the [contribution guide](CONTRIBUTING.md), browse [open issues](https://github.com/Love-or-tire/Typhon-linux-updates/issues), or open an issue to propose an area of work before starting a large change.

---

## See Typhon Linux in Action

These are recordings and screenshots from the project, not mockups. Start with the boot sequence or the installation walkthrough:

| Boot sequence | Installation walkthrough |
| :---: | :---: |
| [Watch the Typhon Linux boot video](https://raw.githubusercontent.com/Love-or-tire/Typhon-linux-updates/main/assets/typhon-boot-preview.webm) | [![Watch the installation and desktop walkthrough](assets/typhon-desktop.png)](https://raw.githubusercontent.com/Love-or-tire/Typhon-linux-updates/main/assets/typhon-guide-en.webm) |

### Desktop and system settings

| macOS-inspired desktop | Windows-friendly settings | Bootloader and recovery |
| :---: | :---: | :---: |
| ![Typhon Linux desktop](assets/typhon-desktop.png) | ![Typhon Linux settings](assets/typhon-settings.png) | ![Typhon GRUB menu](assets/typhon-grub.png) |

### Touchless transfer and terminal

| Share ByHand live demo | Jade-Amethyst terminal |
| :---: | :---: |
| ![Share ByHand touchless transfer demonstration](assets/share-byhand-fx-demo.gif) | ![Typhon Linux terminal](assets/typhon-terminal.png) |

### More real demonstrations

- **Boot animation (WebM):** [Watch or download the 3D boot sequence](https://raw.githubusercontent.com/Love-or-tire/Typhon-linux-updates/main/assets/typhon-boot-preview.webm)
- **Installation and desktop walkthrough (WebM):** [Watch or download the guide](https://raw.githubusercontent.com/Love-or-tire/Typhon-linux-updates/main/assets/typhon-guide-en.webm)
- **Terminal:** See the terminal screenshot above and CLI overview below.
- **One-click app management and built-in ad blocking:** See the current feature overview below; dedicated video recordings are not yet available.

---

## What Makes Typhon Linux Different

- **Familiar for macOS & Windows Switchers**: Frosted glass dock, macOS traffic-light window controls, `Super + I` Settings shortcut (with Windows-style 1-click app uninstall), pure-red accent, **Jade-Amethyst Terminal**, and **Dynamic Island** (retains the last 99 messaging/browser notifications and clears screenshot toasts after 15 seconds).
- **1-Click Apps & Direct `.exe` Support**: Install or remove software visually with **Typhon Center**; double-click `.exe` / `.msi` installers with automatic pre-run malware scanning and direct no-sandbox Wine execution.
- **Unified `typhon` Rust CLI**: Clean native commands for everything — `typhon install`, `typhon remove`, `typhon search`, `typhon run <file.exe>`, `typhon update`, `typhon doctor`, `typhon fix`, `typhon info`.
- **Share ByHand (Phone ↔ PC · PC ↔ Phone · PC ↔ PC · Phone ↔ Phone)**: Touchless hand-gesture transfer inspired by HarmonyOS — works across all 4 directions (Android, Typhon Linux, and Windows). Zero home-screen app icon (lives directly inside the Android Share Sheet & Quick Settings), multi-device Wi-Fi pairing with per-device `pair_key` isolation, and a clean zero-text **Red → Purple → Red** edge-glow language (open hand = Red, grab/carry = Purple, release = Red & instant open).
- **Built-In AdBlock Chrome & TyHelp Recovery**: Pre-configured auto-updating adblock Chrome, plus **TyHelp** 1-click system repair and GRUB Root Recovery Mode.
- **Multilingual Support**: English is the default, with multiple language options for users around the world.

---

## Community & Contributions

- **Contribute code:** Start with the [contribution guide](CONTRIBUTING.md) and [open issues](https://github.com/Love-or-tire/Typhon-linux-updates/issues).
- **Official Discord**: [Typhon Linux Discord](https://discord.gg/gByYt5QZF4)
- **User Experience Survey**: Invite-only; the survey link is shared directly with selected testers.
- **Survey deployment**: Configure email verification and one-response enforcement using the [Firebase setup guide](survey/SURVEY_SETUP.md) before sharing the survey link.
- **Download v1.0.0**: [GitHub Release v1.0.0](https://github.com/Love-or-tire/Typhon-linux-updates/releases/tag/v1.0.0) · [Auto USB Installer](https://love-or-tire.github.io/Typhon-linux-updates/install.html)
- **OTA Manifest**: [manifest.json](manifest.json) · **GPG Signing Key**: [typhon-release-key.gpg](typhon-release-key.gpg)

---

## License & Brand Policy 👁️

The [MIT License](LICENSE) lets you copy, study, modify, and use the source code, including for learning or running your own build. If you publish or distribute a fork, you must remove the Typhon name, logo, and official boot effects and use your own branding. Unofficial or modified builds are not supported or verified by the project and are used at your own risk. Read the full [brand and distribution policy](BRANDING.md).

![I'm watching — animated ASCII Typhon license eye](assets/license-eye.gif)
