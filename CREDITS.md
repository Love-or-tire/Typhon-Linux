# Credits and Attribution

## Project author

**Love-or-tire** — author and upstream maintainer of Typhon Linux.
Repository: <https://github.com/Love-or-tire/Typhon-Linux>
Released under the MIT License, Copyright (c) 2026 Love-or-tire.

If you fork, redistribute or build on this project, credit Love-or-tire as the
original author and follow [BRANDING.md](BRANDING.md). Do not present a modified
build as an official Typhon Linux release.

## Upstream components

| Component | License | Where it is used |
|---|---|---|
| Linux kernel | GPL-2.0 | Base system |
| GNU coreutils, bash, util-linux (lsblk, dd) | GPL-2.0 / GPL-3.0 | USB flashing paths |
| GRUB 2 | GPL-3.0 | Bootloader and root recovery mode |
| Wine | LGPL-2.1 | Running `.exe` / `.msi` programs |
| Chromium and its adblock extension list | BSD-3-Clause and per-extension | Bundled browser, ad blocking |
| Firefox / Font Awesome / Inter and other desktop assets | Their own licenses | Desktop and documentation |
| GitHub Actions runners, Cloudflare Workers, Firebase | Service terms | CI, download mirror, survey backend |

The exact package list and license texts of a specific ISO are the ones inside
that ISO, under `/usr/share/licenses` and `/usr/share/doc`.

## This repository's own files

| File | Author | License |
|---|---|---|
| `scripts/typhon-flash-usb.ps1`, `scripts/typhon-flash-usb.sh` | Love-or-tire | MIT |
| `bot/` (support bot and knowledge base) | Love-or-tire | MIT |
| `survey.html`, `survey/`, `firebase.json` | Love-or-tire | MIT |
| `install.html`, `manifest.json` | Love-or-tire | MIT |
| `.github/workflows/` | Love-or-tire | MIT |
| `assets/*` (screenshots, recordings, artwork) | Love-or-tire | Reserved — see BRANDING.md |

## How to credit

Text form:

    Typhon Linux — Copyright (c) 2026 Love-or-tire — MIT licensed.
    https://github.com/Love-or-tire/Typhon-Linux

In a build that uses the code but not the brand:

    Based on Typhon Linux by Love-or-tire (MIT). Unofficial build, not endorsed
    by the original author. https://github.com/Love-or-tire/Typhon-Linux
