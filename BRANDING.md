# Typhon Linux — Brand, Distribution and Attribution Policy

Author and upstream maintainer: **Love-or-tire** — <https://github.com/Love-or-tire>
Project home: <https://github.com/Love-or-tire/Typhon-Linux>
License for the original code: [MIT](LICENSE), Copyright (c) 2026 Love-or-tire.

This page explains three separate things that are easy to confuse: what the MIT
license gives you, what the Typhon brand reserves, and how attribution has to
look when you publish something built from this project.

---

## 1. Who owns what

| Thing | Owner | Terms |
|---|---|---|
| Original source code in this repo (scripts, bot, survey, installer page, workflow, OTA metadata) | Love-or-tire | [MIT](LICENSE) |
| The names "Typhon" and "Typhon Linux" used as a product or distribution name | Love-or-tire | Reserved — not granted by MIT |
| Typhon logo, icons, wallpaper, screenshots and other identifying artwork | Love-or-tire | Reserved — not granted by MIT |
| Official boot animation, boot effects and the Jade-Amethyst terminal theme files | Love-or-tire | Reserved — not granted by MIT |
| Linux kernel, GNU toolchain, desktop stack, firmware and distribution packages | Their respective upstreams | Their own licenses, listed in [THIRD-PARTY.md](THIRD-PARTY.md) |

The MIT license is a copyright license for code. It does not grant trademark
rights, and it does not grant permission to present a modified build as the
official Typhon Linux product.

---

## 2. What you may do with the code

You may, without asking and without paying:

- read, study and learn from the source;
- build it, run it, break it, and fix it in private;
- modify it for yourself, your school, your company or your friends;
- publish modified source under the MIT license, keeping the copyright notice
  and the permission notice intact;
- redistribute a modified build, including commercially, **if** you follow
  section 4 below.

You must keep, in every copy or substantial portion of the code:

    MIT License
    Copyright (c) 2026 Love-or-tire

---

## 3. What the brand reservation covers

If you publish, promote or distribute a build derived from Typhon Linux, you
may not use:

- "Typhon", "Typhon Linux" or a confusingly similar name as the name of your
  product, distribution, project, repository or organisation;
- the official logo, app icons, wallpaper, screenshots or marketing artwork as
  your own identity;
- the official boot animation, boot effects and terminal theme as if they were
  part of your product;
- the domain names, social handles, Discord server name or release URLs of the
  project.

Replace them with your own name, logo, boot visuals and URLs. A fork that keeps
the Typhon name and artwork on the download page is the one case that reliably
gets a takedown request.

**Factual references are always fine.** You may write "based on Typhon Linux by
Love-or-tire", link to this repository, compare builds, or quote the source in
an article, as long as a reasonable reader cannot think your build is the
official one or is endorsed by Love-or-tire.

---

## 4. Attribution rule for forks and derivatives

If you distribute a modified build or a derived project, include a notice that
is at least this explicit, in your README and in your download page:

    This build is a modified version of Typhon Linux.
    Original project: https://github.com/Love-or-tire/Typhon-Linux
    Original author: Love-or-tire
    Original code license: MIT (Copyright (c) 2026 Love-or-tire)
    This build is unofficial and is not supported or endorsed by Love-or-tire.
    Changes made by this fork: <one or two lines>

A copy of the original MIT text must travel with the source you distribute, and
the file name may be LICENSE or LICENSE-MIT, but it must not be removed.

---

## 5. Official vs unofficial builds

Official builds are the images and files published through:

- the GitHub releases of <https://github.com/Love-or-tire/Typhon-Linux>;
- the download pages the project itself links to, including
  <https://typhon-linux.typhon-linux-1.workers.dev> and
  <https://love-or-tire.github.io/Typhon-Linux/install.html>.

Anything from anywhere else is unofficial: it is not verified, not tested and
not supported. Verify any download with the published SHA-256
`c26d1536592274594a95882cdafe9656410e567fd25f1e85829493e8595e4677` and check the
signature with `typhon-release-key.gpg` before you boot it. If the hash differs,
treat the file as untrusted.

Real downloads and real boots are counted only for official builds. This
project does not run a background check on your machine; the installer scripts
send at most one anonymous "download/copy/flash" event, and the opt-in boot
marker described in the release notes is off unless you turn it on.

---

## 6. Third-party material

Typhon Linux is built on top of other people's work: the Linux kernel, GNU
userspace, the desktop stack, Wine, Chromium and the distribution packages.
Those components stay under their own licenses. If you redistribute an image,
you are responsible for carrying the license texts that the image's packages
require — the MIT license on this repository's own code does not replace them.

Assets in `assets/` (screenshots, recordings, the licence eye animation) are
project artwork covered by section 3.

---

## 7. If you are unsure

Open an issue on <https://github.com/Love-or-tire/Typhon-Linux/issues> with the
exact use you plan (name, artwork direction, redistribution channel) and ask
before you publish. Asking costs nothing; relaunching a release page under a new
name costs a weekend.