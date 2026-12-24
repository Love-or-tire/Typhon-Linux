#!/bin/bash
# Typhon Linux: one command turns an Ubuntu 26.04/26.10 GNOME install into the Typhon desktop.
#
#   curl -fsSL https://github.com/Love-or-tire/Typhon-Linux/releases/latest/download/typhon-install.sh | sudo bash
#
# Run it from your own account with sudo (or without it: the script then asks for sudo itself).
# What it does (asks for sudo once):
#   1. Downloads typhon-desktop.tar.zst from the release and checks its SHA-256.
#   2. Puts the desktop in place: shell components, themes, wallpapers, Share ByHand, dconf defaults.
#   3. Moves the stock extensions that fight it (Ubuntu Dock, desktop icons, tiling assistant) aside
#      with dpkg-divert, so the packages stay installed and apt keeps working. Undo: typhon-install.sh --undo
#   4. Installs the apps of the Typhon app list (core/build/packages/typhon-apps.list) and Chrome.
#   5. Installs the Typhon builds of GNOME Shell, Settings and Help (patched .deb files from the release)
#      when the Ubuntu base version matches, the one-click repair that the GRUB menu offers, and Claude Desktop.
#   6. Gives your account the Typhon GTK styling (your old files are kept as *.before-typhon).
#   7. Turns on fingerprint login (fprintd) and Typhon Hello, passkeys in Chrome unlocked by the fingerprint.
# Options: --no-apps (desktop only), --apps-only (the desktop is already there, as on the Typhon ISO), --undo.
set -euo pipefail

REPO=Love-or-tire/Typhon-Linux
REL="https://github.com/$REPO/releases/latest/download"
RETIRED=/usr/share/gnome-shell/extensions-retired
STOCK=(ubuntu-dock@ubuntu.com ding@rastersoft.com tiling-assistant@ubuntu.com
       snapd-search-provider@canonical.com web-search-provider@ubuntu.com snapd-prompting@canonical.com)
APPS=1
APPS_ONLY=0
for a in "$@"; do
    case $a in
        --no-apps) APPS=0 ;;
        --apps-only) APPS_ONLY=1 ;;
        --undo) UNDO=1 ;;
        *) echo "unknown option: $a" >&2; exit 2 ;;
    esac
done

say() { printf '\033[1;31m▸\033[0m %s\n' "$*"; }
if [[ $EUID -eq 0 ]]; then
    TARGET_USER=${SUDO_USER:-}
    if [[ -z $TARGET_USER || $TARGET_USER == root ]]; then
        TARGET_USER=$(logname 2>/dev/null || true)
        [[ -n $TARGET_USER && $TARGET_USER != root ]] ||
            TARGET_USER=$(awk -F: '$3>=1000 && $3<60000 {print $1; exit}' /etc/passwd)
    fi
    [[ -n $TARGET_USER && $TARGET_USER != root ]] || {
        echo "Run it from your own account: curl -fsSL $REL/typhon-install.sh | sudo bash" >&2; exit 1; }
    sudo() { "$@"; }          # already root: the sudo calls below just run
    as_user() { runuser -u "$TARGET_USER" -- "$@"; }
else
    TARGET_USER=$USER
    as_user() { "$@"; }
fi
TARGET_HOME=$(getent passwd "$TARGET_USER" | cut -d: -f6)

if [[ ${UNDO:-0} == 1 ]]; then
    for u in "${STOCK[@]}"; do
        [[ -d $RETIRED/$u ]] || continue
        while read -r f; do
            sudo dpkg-divert --quiet --local --rename --remove "$f" || true
        done < <(dpkg-divert --list | awk -v d="/usr/share/gnome-shell/extensions/$u/" 'index($3,d)==1{print $3}')
    done
    say "Stock extensions are back. Log out and in again."
    exit 0
fi

command -v gnome-shell >/dev/null || { echo "Needs Ubuntu with GNOME." >&2; exit 1; }
WORK=$(mktemp -d)
trap 'rm -rf -- "$WORK"' EXIT

if [[ $APPS_ONLY == 0 ]]; then
say "Downloading the Typhon desktop"
curl -fL --progress-bar -o "$WORK/typhon-desktop.tar.zst" "$REL/typhon-desktop.tar.zst"
curl -fsSL -o "$WORK/typhon-desktop.tar.zst.sha256" "$REL/typhon-desktop.tar.zst.sha256"
(cd "$WORK" && sha256sum -c typhon-desktop.tar.zst.sha256)

say "Installing the desktop (sudo)"
sudo apt-get install -y zstd dconf-cli >/dev/null
sudo tar --zstd -xf "$WORK/typhon-desktop.tar.zst" -C / --no-same-owner --exclude=etc/dconf/db/local
grep -qx 'system-db:local' /etc/dconf/profile/user 2>/dev/null ||
    printf 'user-db:user\nsystem-db:local\n' | sudo tee /etc/dconf/profile/user >/dev/null
# Emoji picker: Ctrl+Alt+Space (Super+. stays as a second shortcut).
sudo install -d /etc/dconf/db/local.d
sudo tee /etc/dconf/db/local.d/99-typhon-emoji >/dev/null <<'EMOJI'
[desktop/ibus/panel/emoji]
hotkey=@as []

[org/gnome/settings-daemon/plugins/media-keys]
custom-keybindings=['/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/', '/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/typhon-emoji-super/']

[org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0]
name='Typhon Emoji & Symbols'
command='/usr/local/bin/typhon-emoji-picker'
binding='<Control><Alt>space'

[org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/typhon-emoji-super]
name='Typhon Emoji (Super+.)'
command='/usr/local/bin/typhon-emoji-picker'
binding='<Super>period'
EMOJI
sudo dconf update

say "Moving stock extensions aside"
sudo mkdir -p "$RETIRED"
for u in "${STOCK[@]}"; do
    d=/usr/share/gnome-shell/extensions/$u
    [[ -d $d ]] || continue
    while read -r f; do
        rel=${f#/usr/share/gnome-shell/extensions/}
        sudo mkdir -p "$(dirname "$RETIRED/$rel")"
        sudo dpkg-divert --quiet --local --rename --divert "$RETIRED/$rel" --add "$f"
    done < <(find "$d" -type f)
    sudo find "$d" -depth -type d -empty -delete
done

say "Fingerprint login and passkeys"
# fprintd for sudo / lock screen / polkit, and Typhon Hello: a virtual security key that Chrome uses for passkeys.
sudo apt-get install -y fprintd libpam-fprintd python3-cryptography >/dev/null || true
sudo modprobe uhid 2>/dev/null || true
sudo udevadm control --reload 2>/dev/null || true
sudo udevadm trigger --subsystem-match=misc --sysname-match=uhid 2>/dev/null || true
sudo pam-auth-update --enable fprintd 2>/dev/null || true

fi

if [[ $APPS == 1 ]]; then
    say "Installing apps"
    if ! command -v google-chrome-stable >/dev/null; then
        curl -fsSL -o "$WORK/chrome.deb" https://dl.google.com/linux/direct/google-chrome-stable_current_amd64.deb
        sudo apt-get install -y "$WORK/chrome.deb"
    fi
    curl -fsSL -o "$WORK/apps.list" "$REL/typhon-apps.list"
    mapfile -t want < <(grep -v '^#' "$WORK/apps.list" | sed '/^$/d')
    have=()
    for p in "${want[@]}"; do apt-cache show "$p" >/dev/null 2>&1 && have+=("$p"); done
    sudo apt-get install -y "${have[@]}"
fi

if [[ $APPS == 1 ]]; then
    say "Typhon builds of GNOME Shell, Settings and Help"
    # The patched packages were built on top of one Ubuntu version; on any other they could break the system.
    curl -fsSL -o "$WORK/typhon-debs.tar" "$REL/typhon-debs.tar"
    curl -fsSL -o "$WORK/typhon-debs.tar.sha256" "$REL/typhon-debs.tar.sha256"
    (cd "$WORK" && sha256sum -c typhon-debs.tar.sha256)
    mkdir -p "$WORK/debs" && tar -xf "$WORK/typhon-debs.tar" -C "$WORK/debs"
    want_debs=()
    for d in "$WORK"/debs/*.deb; do
        pkg=$(dpkg-deb -f "$d" Package); ver=$(dpkg-deb -f "$d" Version); base=${ver%+typhon*}
        cur=$(dpkg-query -W -f='${Version}' "$pkg" 2>/dev/null || true)
        if [[ $cur == "$base" || $cur == "$ver" ]]; then want_debs+=("$d"); else
            echo "  skip $pkg: needs Ubuntu build $base, this system has ${cur:-none}"; fi
    done
    (( ${#want_debs[@]} )) && sudo apt-get install -y --allow-downgrades "${want_debs[@]}"

    say "One-click repair (GRUB menu entry + typhon-help CLI)"
    for f in typhon-help:/usr/local/bin/typhon-help:755 \
             typhon-boot-repair:/usr/libexec/typhon/boot-repair:755 \
             42_typhon:/etc/grub.d/42_typhon:755 \
             typhon-boot-repair.target:/etc/systemd/system/typhon-boot-repair.target:644 \
             typhon-boot-repair.service:/etc/systemd/system/typhon-boot-repair.service:644 \
             io.typhon.help.boot-repair.policy:/usr/share/polkit-1/actions/io.typhon.help.boot-repair.policy:644; do
        IFS=: read -r name dst mode <<< "$f"
        curl -fsSL -o "$WORK/$name" "https://raw.githubusercontent.com/$REPO/main/core/system/repair/$name"
        sudo install -Dm"$mode" "$WORK/$name" "$dst"
    done
    sudo ln -sf /usr/local/bin/typhon-help /usr/local/bin/typhon-repair
    sudo systemctl daemon-reload
    sudo systemctl enable typhon-boot-repair.service
    sudo update-grub >/dev/null 2>&1 || true

    say "Claude Desktop"
    if ! dpkg -s claude-desktop >/dev/null 2>&1; then
        curl -fsSL -o "$WORK/claude.asc" "$REL/claude-desktop-archive-keyring.asc"
        sudo install -Dm644 "$WORK/claude.asc" /usr/share/keyrings/claude-desktop-archive-keyring.asc
        echo "deb [arch=amd64,arm64 signed-by=/usr/share/keyrings/claude-desktop-archive-keyring.asc] https://downloads.claude.ai/claude-desktop/apt/stable stable main" |
            sudo tee /etc/apt/sources.list.d/claude-desktop.list >/dev/null
        sudo apt-get update -qq && sudo apt-get install -y claude-desktop || echo "  Claude Desktop was not installed"
    fi
fi

if [[ $APPS_ONLY == 0 ]]; then
say "Styling your account"
as_user bash -s "$TARGET_HOME" <<'ACCOUNT'
HOME_DIR=$1
for f in chrome-flags.conf electron-flags.conf gtk-3.0/gtk.css gtk-3.0/settings.ini gtk-4.0/gtk.css gtk-4.0/gtk-dark.css gtk-4.0/settings.ini environment.d/60-typhon-qt.conf; do
    [[ -f /etc/skel/.config/$f ]] || continue
    dst=$HOME_DIR/.config/$f
    mkdir -p "$(dirname "$dst")"
    [[ -f $dst && ! -f $dst.before-typhon ]] && cp -- "$dst" "$dst.before-typhon"
    cp -- "/etc/skel/.config/$f" "$dst"
done
cp -rn /etc/skel/.config/gtk-3.0/windows-assets "$HOME_DIR/.config/gtk-3.0/" 2>/dev/null || true
cp -rn /etc/skel/.config/gtk-4.0/assets /etc/skel/.config/gtk-4.0/windows-assets "$HOME_DIR/.config/gtk-4.0/" 2>/dev/null || true
ACCOUNT
as_user env XDG_RUNTIME_DIR="/run/user/$(id -u "$TARGET_USER")" systemctl --user daemon-reload 2>/dev/null || true
as_user env XDG_RUNTIME_DIR="/run/user/$(id -u "$TARGET_USER")" systemctl --user enable --now airdrop-byhand.service 2>/dev/null || true

fi

say "Done. Log out and in again to start the Typhon desktop."
