# Typhon Linux

<p align="center">
  <a href="https://typhon-linux.typhon-linux-1.workers.dev/">
    <img src="https://img.shields.io/badge/%E2%AC%87%EF%B8%8F_DOWNLOAD-CLICK_HERE_TO_GET_TYPHON-ff1744?style=for-the-badge&labelColor=7a0016" alt="Download Typhon Linux" height="56">
  </a>
</p>

<p align="center">
  <b><a href="https://typhon-linux.typhon-linux-1.workers.dev/">&rarr; Download ISO 1.1.1 (1.78 GiB, Cloudflare) &larr;</a></b><br>
  <sub>AMD64 &middot; one resumable file &middot; live <code>sudo</code> password: <code>2006</code> &middot; <a href="https://github.com/Love-or-tire/Typhon-Linux/releases/tag/v1.1.1">GitHub Release</a> &middot; <a href="https://love-or-tire.github.io/Typhon-Linux/install.html">USB Flasher</a></sub>
</p>

**Typhon Linux** is an early-stage desktop Linux OS project working toward a **Rust-based system core**, built to feel familiar for macOS and Windows switchers with one-command app setup, parallel fingerprint & Touch ID passkeys, Share ByHand, and 1-click GRUB system repair.

Author and upstream maintainer: **Love-or-tire** · MIT licensed · [Brand policy](BRANDING.md) · [Credits](CREDITS.md)

[![Discord](https://img.shields.io/badge/Discord-Typhon%20Linux-5865F2?logo=discord&logoColor=white)](https://discord.gg/gByYt5QZF4)
[![Contributions welcome](https://img.shields.io/badge/Contributions-welcome-brightgreen)](CONTRIBUTING.md)
[![Release](https://img.shields.io/badge/Release-v1.1.1-crimson)](https://github.com/Love-or-tire/Typhon-Linux/releases/tag/v1.1.1)
[![License](https://img.shields.io/badge/License-MIT-blue)](LICENSE)

---

## Download ISO & Pull All Apps

- **Download page:** https://typhon-linux.typhon-linux-1.workers.dev/
- **Direct ISO:** https://typhon-linux.typhon-linux-1.workers.dev/iso
- **File:** `typhon-1.1.1-lite-amd64.iso` · `1,906,126,848 bytes` (`1.78 GiB`) · `sha256`: `e8dbccb2e1d551248da6d321e0768c7671181885990315c9ce70fca29f01114e`

```bash
# Download & verify ISO
curl -fL -C - -o typhon-1.1.1-lite-amd64.iso https://typhon-linux.typhon-linux-1.workers.dev/iso
echo "e8dbccb2e1d551248da6d321e0768c7671181885990315c9ce70fca29f01114e  typhon-1.1.1-lite-amd64.iso" | sha256sum -c
```

### One command to install all apps & UI configs (zero personal data)

After booting or installing the light ISO (live `sudo` password: `2006`), run **one short command** in Terminal to pull every desktop app, Electron suite (Typhon Office, Antigravity, Zalo, Claude Desktop), browser, Zoom, developer/security tools and Wayland/GPU UI config from GitHub:

```bash
sudo typhon-install
```

Or run from any fresh Ubuntu 26.04 / 26.10 GNOME desktop:

```bash
curl -fsSL typhon-linux.typhon-linux-1.workers.dev/a | sudo bash
```

---

## Highlights & VM Screenshots

Captured directly from booting `typhon-1.1.1-lite-amd64.iso` in QEMU/KVM:

| Desktop (Dynamic Island & CPU/RAM Icons) | Dynamic Island Settings | Terminal (`typhon-help --check`) |
| :---: | :---: | :---: |
| ![Typhon 1.1.1 desktop](assets/typhon-desktop.png) | ![Typhon 1.1.1 Settings](assets/typhon-settings.png) | ![Typhon 1.1.1 terminal](assets/typhon-terminal.png) |

- **macOS & Windows familiarity**: Dynamic Island, traffic-light window controls, Genie dock minimize animation, symbolic CPU/RAM/temp icons, Jade-Amethyst terminal, Unikey, and preinstalled CUPS printer drivers.
- **Always-on Fingerprint & Touch ID Passkeys**: Parallel fingerprint login alongside password (Windows Hello style), background `sudo`/polkit fingerprint verification, and Chrome Passkeys (`typhon-hello`) linked to Dynamic Island's green tick.
- **Share ByHand**: Touchless hand-gesture transfer between Phone and PC.
- **Typhon Help & 1-Click GRUB Repair**: Auto-diagnose and repair disk, packages, desktop, network, and GRUB from the boot menu, GUI Help, or CLI (`typhon-help`).

---

## Community & Links

- **Official Discord:** [Typhon Linux Discord](https://discord.gg/gByYt5QZF4)
- **Contribute:** [CONTRIBUTING.md](CONTRIBUTING.md) · [Open Issues](https://github.com/Love-or-tire/Typhon-Linux/issues)
- **OTA Manifest:** [manifest.json](manifest.json) · **GPG Key:** [typhon-release-key.gpg](typhon-release-key.gpg)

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
