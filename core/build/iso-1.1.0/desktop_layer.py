#!/usr/bin/env python3
"""Make Typhon 1.1.0: the 1.0.0 ISO (debranded) plus the Typhon desktop.

Adds one squashfs layer, casper/zz-typhon-desktop.squashfs (sorts after the debrand layer), that holds
only files picked here: the shell components, themes, wallpapers, GTK styling for new accounts,
Share ByHand (daemon, Files and Chrome items) and dconf defaults. Nothing from a home directory but
those named below, so no personal data goes in. No root needed.

    desktop_layer.py BASE.iso OUT.iso [--work DIR]

BASE is the debranded 1.0.0 (typhon-1.0.0-typhon-logo-amd64.iso). The ISO runs GNOME 51, so the
components go in as system extensions enabled by default (the gnome-shell 50 build on the
development machine cannot go in: other library versions).
"""
import argparse
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

HOME = pathlib.Path("/home/phuc")
REPO = HOME / "typhon-src"
LAYER = "zz-typhon-desktop.squashfs"
COMPONENTS = pathlib.Path("/usr/share/gnome-shell/typhon")
SKIP = shutil.ignore_patterns("*.pre-*", "*.orig", "*.bak*", "*.before*", "__pycache__")

# Stock extensions that would fight ours (dock, tiling, desktop icons) or phone home.
WHITEOUT = [f"usr/share/gnome-shell/extensions/{u}" for u in (
    "ubuntu-dock@ubuntu.com", "ding@rastersoft.com", "tiling-assistant@ubuntu.com",
    "snapd-search-provider@canonical.com", "web-search-provider@ubuntu.com", "snapd-prompting@canonical.com")]

WALLPAPER = "/usr/share/backgrounds/typhon-macos/typhon-sequoia-sunrise.png"
# Newer component copies than the installed ones (applied over COMPONENTS).
OVERRIDES = [pathlib.Path("/home/phuc/typhon-archive/stages/typhon-stage-20261218-i")]
# zsh for the ISO's own release (stonking), registered in dpkg's database so apt knows it is installed.
ZSH_DEBS = pathlib.Path("/var/tmp/typhon-zsh-debs")
PTYXIS_PROFILE = "ddcf7805c2cb00b151ee276d6b1d607a"
ZSHRC = """# Typhon zsh
HISTFILE=~/.zsh_history HISTSIZE=10000 SAVEHIST=10000
setopt share_history hist_ignore_dups autocd
autoload -Uz compinit && compinit
autoload -Uz colors && colors
PROMPT='%F{magenta}%n%f@%F{green}%m%f %F{blue}%~%f %# '
[ -f /usr/share/zsh-autosuggestions/zsh-autosuggestions.zsh ] && . /usr/share/zsh-autosuggestions/zsh-autosuggestions.zsh
[ -f /usr/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh ] && . /usr/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh
"""


def run(*cmd, **kw):
    subprocess.run([str(c) for c in cmd], check=True, **kw)


def copy(src, dst):
    src, dst = pathlib.Path(src), pathlib.Path(dst)
    dst.parent.mkdir(parents=True, exist_ok=True)
    if src.is_dir():
        shutil.copytree(src, dst, symlinks=True, ignore=SKIP, dirs_exist_ok=True)
    else:
        shutil.copy2(src, dst)


def dconf_defaults(uuids):
    q = lambda xs: "[" + ", ".join(f"'{x}'" for x in xs) + "]"
    return f"""# Typhon 1.1.0 desktop (desktop_layer.py)
[org/gnome/shell]
enabled-extensions={q(uuids)}
disable-user-extensions=false
favorite-apps=['google-chrome.desktop', 'org.gnome.Nautilus.desktop', 'org.gnome.Ptyxis.desktop', 'org.gnome.Settings.desktop']

[org/gnome/desktop/interface]
color-scheme='prefer-dark'
gtk-theme='WhiteSur-Dark-red'
icon-theme='WhiteSur-macOS'
cursor-theme='Typhon-Crimson'

[org/gnome/desktop/background]
picture-uri='file://{WALLPAPER}'
picture-uri-dark='file://{WALLPAPER}'

[org/gnome/desktop/screensaver]
picture-uri='file://{WALLPAPER}'

[org/gnome/desktop/wm/preferences]
button-layout='close,minimize,maximize:'
theme='WhiteSur-Dark-red'
titlebar-font='Noto Sans Bold 11'

[org/gnome/desktop/input-sources]
sources=[('xkb', 'us'), ('ibus', 'Unikey')]
per-window=false

[org/gnome/desktop/peripherals/touchpad]
click-method='areas'

[org/gnome/Ptyxis]
default-profile-uuid='{PTYXIS_PROFILE}'
profile-uuids=['{PTYXIS_PROFILE}']

[org/gnome/Ptyxis/Profiles/{PTYXIS_PROFILE}]
palette='Typhon Jade-Amethyst'
use-custom-command=true
custom-command='/usr/bin/zsh'

[org/gnome/shell/extensions/user-theme]
name='WhiteSur-Dark-red'

[org/gnome/shell/extensions/dash-to-dock]
autohide=true
intellihide=false
dock-fixed=false
require-pressure-to-show=false
show-delay=0.05
hide-delay=0.2
show-show-apps-button=false
show-trash=false
show-mounts=false
dash-max-icon-size=48
background-opacity=0.35
click-action='minimize-or-previews'

[org/gnome/shell/extensions/isle]
island-shape='pill'
open-on='hover'
open-size='large'
top-bar-style='glass'
top-bar-opacity=0
hidden-pages=['focus', 'reminders']
"""


def base_file(work, path):
    return subprocess.run(["unsquashfs", "-cat", work / "filesystem.squashfs", path],
                          check=True, capture_output=True).stdout.decode()


def install_debs(layer, work):
    """Unpack the zsh debs and add them to dpkg's status, as dpkg itself would."""
    status = base_file(work, "var/lib/dpkg/status").rstrip("\n") + "\n"
    info = layer / "var/lib/dpkg/info"
    info.mkdir(parents=True, exist_ok=True)
    debs = sorted(ZSH_DEBS.glob("*.deb"))
    if not debs:
        sys.exit(f"error: no debs in {ZSH_DEBS}")
    for deb in debs:
        run("dpkg-deb", "-x", deb, layer)
        control = subprocess.run(["dpkg-deb", "-f", deb], check=True, capture_output=True, text=True).stdout
        name = re.search(r"^Package: (\S+)", control, re.M).group(1)
        arch = re.search(r"^Architecture: (\S+)", control, re.M).group(1)
        control = re.sub(r"^Package: .*\n", "", control, count=1, flags=re.M)
        status += f"\nPackage: {name}\nStatus: install ok installed\n{control.rstrip()}\n"
        files = subprocess.run(["dpkg-deb", "-c", deb], check=True, capture_output=True, text=True).stdout
        paths = sorted({"/" + l.split(None, 5)[5].split(" -> ")[0].lstrip("./").rstrip("/") for l in files.splitlines()} - {"/"})
        key = name  # Multi-Arch: no for these, so dpkg names the list after the package alone
        (info / f"{key}.list").write_text("/.\n" + "\n".join(paths) + "\n")
    (layer / "var/lib/dpkg/status").write_text(status)
    shells = base_file(work, "etc/shells").rstrip("\n") + "\n"
    for sh in ("/bin/zsh", "/usr/bin/zsh"):
        if sh not in shells.split():
            shells += sh + "\n"
    (layer / "etc/shells").write_text(shells)
    adduser = base_file(work, "etc/adduser.conf")
    adduser = re.sub(r"(?m)^#?DSHELL=.*$", "DSHELL=/usr/bin/zsh", adduser)
    (layer / "etc/adduser.conf").write_text(adduser)
    useradd = base_file(work, "etc/default/useradd")
    useradd = re.sub(r"(?m)^#?\s*SHELL=.*$", "SHELL=/usr/bin/zsh", useradd)
    (layer / "etc/default/useradd").parent.mkdir(parents=True, exist_ok=True)
    (layer / "etc/default/useradd").write_text(useradd)
    print(f"debs: {', '.join(d.name for d in debs)}", flush=True)


def build_layer(base_iso, work):
    layer = work / "layer"
    shutil.rmtree(layer, ignore_errors=True)
    ext = layer / "usr/share/gnome-shell/extensions"
    uuids = sorted(p.name for p in COMPONENTS.iterdir() if p.is_dir())
    for u in uuids:
        copy(COMPONENTS / u, ext / u)
        for o in OVERRIDES:
            if (o / u).is_dir():
                copy(o / u, ext / u)
        meta = ext / u / "metadata.json"
        m = json.loads(meta.read_text())
        if "51" not in m.get("shell-version", []):
            m["shell-version"] = [*m.get("shell-version", []), "51"]
            meta.write_text(json.dumps(m, indent=2, ensure_ascii=False) + "\n")

    for name in ("WhiteSur-macOS", "WhiteSur-cursors", "Typhon-Crimson"):
        copy(f"/usr/share/icons/{name}", layer / "usr/share/icons" / name)
    copy("/usr/share/themes/WhiteSur-Dark-red", layer / "usr/share/themes/WhiteSur-Dark-red")
    copy(HOME / ".local/share/backgrounds/typhon-macos", layer / "usr/share/backgrounds/typhon-macos")

    skel = layer / "etc/skel/.config"
    for f in ("gtk.css", "settings.ini", "windows-assets"):
        copy(HOME / ".config/gtk-3.0" / f, skel / "gtk-3.0" / f)
    for f in ("gtk.css", "gtk-dark.css", "settings.ini", "assets", "windows-assets"):
        copy(HOME / ".config/gtk-4.0" / f, skel / "gtk-4.0" / f)

    # Terminal: the Jade-Amethyst palette; zsh as every new account's shell.
    copy(HOME / ".local/share/org.gnome.Ptyxis/palettes/typhon-jade-amethyst.palette",
         layer / "etc/skel/.local/share/org.gnome.Ptyxis/palettes/Typhon Jade-Amethyst.palette")
    (layer / "etc/skel/.zshrc").write_text(ZSHRC)
    install_debs(layer, work)
    # A home with no zsh startup file gets Typhon's .zshrc instead of zsh's first-run menu.
    (layer / "etc/zsh/newuser.zshrc.recommended").write_text(ZSHRC)
    (layer / "usr/share/zsh/5.9/scripts/newuser").write_text(
        "# Typhon: give a new home the system .zshrc quietly; zsh reads it right after this.\n"
        "[[ -e $HOME/.zshrc ]] || cp /etc/zsh/newuser.zshrc.recommended $HOME/.zshrc 2>/dev/null\n")
    # The live account's home is not filled from /etc/skel, so copy what is missing at every login.
    unit = layer / "usr/lib/systemd/user/typhon-skel.service"
    unit.parent.mkdir(parents=True, exist_ok=True)
    unit.write_text("""[Unit]
Description=Typhon: copy missing /etc/skel files into the home folder
Before=graphical-session-pre.target

[Service]
Type=oneshot
ExecStart=/bin/sh -c 'cd /etc/skel && find . ! -type d | while read -r f; do [ -e "$$HOME/$$f" ] || [ -L "$$HOME/$$f" ] || { mkdir -p "$$HOME/$$(dirname "$$f")" && cp -P "$$f" "$$HOME/$$f"; }; done; exit 0'

[Install]
WantedBy=graphical-session-pre.target
""")
    wants = unit.parent / "graphical-session-pre.target.wants"
    wants.mkdir(exist_ok=True)
    (wants / "typhon-skel.service").unlink(missing_ok=True)
    (wants / "typhon-skel.service").symlink_to("../typhon-skel.service")

    # Share ByHand: daemon (built from core/rust/services/typhon-airdrop-byhand), user unit, menu items.
    copy(HOME / ".local/libexec/typhon/typhon-airdrop-byhand", layer / "usr/libexec/typhon/typhon-airdrop-byhand")
    copy("/usr/lib/systemd/user/airdrop-byhand.service", layer / "usr/lib/systemd/user/airdrop-byhand.service")
    wants = layer / "etc/systemd/user/default.target.wants"
    wants.mkdir(parents=True)
    (wants / "airdrop-byhand.service").symlink_to("/usr/lib/systemd/user/airdrop-byhand.service")
    copy(REPO / "core/desktop/nautilus/typhon-context-menu.py",
         layer / "usr/share/nautilus-python/extensions/typhon-context-menu.py")
    copy(REPO / "core/desktop/chrome/sharebyhand-extension", layer / "usr/share/typhon/chrome/sharebyhand-extension")

    # dconf: the ISO's own defaults first, ours after (later files win), compiled into db/local.
    dd = layer / "etc/dconf/db/local.d"
    dd.mkdir(parents=True)
    with open(dd / "00-typhon-defaults", "wb") as f:
        run("unsquashfs", "-cat", work / "filesystem.squashfs", "etc/dconf/db/local.d/00-typhon-defaults", stdout=f)
    (dd / "10-typhon-desktop").write_text(dconf_defaults(uuids))
    run("dconf", "compile", layer / "etc/dconf/db/local", dd)

    for p in WHITEOUT:
        (layer / p).parent.mkdir(parents=True, exist_ok=True)
    whiteouts = work / "whiteouts.txt"
    whiteouts.write_text("".join(f'"{p}" c 000 0 0 0 0\n' for p in WHITEOUT))

    layer.chmod(0o755)
    for f in layer.rglob("*"):
        if not f.is_symlink():
            f.chmod(0o755 if f.is_dir() or (f.stat().st_mode & 0o111) else 0o644)
    # Words that must not ship: this machine's home path, plus the builder's own names from
    # TYPHON_PRIVATE_WORDS (space separated), so the script itself names nobody.
    words = [str(HOME)] + os.environ.get("TYPHON_PRIVATE_WORDS", "").split()
    leaks = subprocess.run(["grep", "-rlI", *[a for w in words for a in ("-e", w)], layer],
                           capture_output=True, text=True).stdout.split()
    if leaks:
        sys.exit("error: personal data in the layer:\n" + "\n".join(leaks))
    target = work / LAYER
    run("mksquashfs", layer, target, "-all-root", "-no-xattrs", "-comp", "zstd", "-pf", whiteouts,
        "-noappend", "-quiet", "-no-progress", "-mkfs-time", "0", "-all-time", "0")
    print(f"layer: {len(uuids)} components, {len(WHITEOUT)} stock extensions hidden, "
          f"{target.stat().st_size / 2**20:.0f} MiB", flush=True)
    return target


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("iso", type=pathlib.Path)
    ap.add_argument("dest", type=pathlib.Path)
    ap.add_argument("--work", type=pathlib.Path, default=pathlib.Path("/var/tmp/typhon-iso-work"))
    a = ap.parse_args()
    if a.dest.exists():
        sys.exit(f"error: {a.dest} exists, not overwriting it")
    a.work.mkdir(parents=True, exist_ok=True)
    if not (a.work / "filesystem.squashfs").exists():
        run("xorriso", "-osirrox", "on", "-indev", a.iso, "-extract", "/casper/filesystem.squashfs",
            a.work / "filesystem.squashfs", stderr=subprocess.DEVNULL)
    target = build_layer(a.iso, a.work)
    part = a.dest.with_name(a.dest.name + ".part")
    part.unlink(missing_ok=True)
    run("xorriso", "-indev", a.iso, "-outdev", part, "-boot_image", "any", "replay", "-hfsplus", "off",
        "-map", target, f"/casper/{LAYER}")
    part.rename(a.dest)
    print("iso:", a.dest)


if __name__ == "__main__":
    main()
