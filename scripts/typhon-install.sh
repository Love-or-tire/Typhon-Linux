#!/bin/bash
# Typhon Linux: one command turns an Ubuntu 26.04/26.10 GNOME install into the Typhon desktop.
#
#   curl -fsSL https://github.com/Love-or-tire/Typhon-Linux/releases/latest/download/typhon-install.sh | bash
#
# What it does (asks for sudo once):
#   1. Downloads typhon-desktop.tar.zst from the release and checks its SHA-256.
#   2. Puts the desktop in place: shell components, themes, wallpapers, Share ByHand, dconf defaults.
#   3. Moves the stock extensions that fight it (Ubuntu Dock, desktop icons, tiling assistant) aside
#      with dpkg-divert, so the packages stay installed and apt keeps working. Undo: typhon-install.sh --undo
#   4. Installs the apps of the Typhon app list (core/build/packages/typhon-apps.list) and Chrome.
#   5. Gives your account the Typhon GTK styling (your old files are kept as *.before-typhon).
# Options: --no-apps (desktop only), --undo.
set -euo pipefail

REPO=Love-or-tire/Typhon-Linux
REL="https://github.com/$REPO/releases/latest/download"
RETIRED=/usr/share/gnome-shell/extensions-retired
STOCK=(ubuntu-dock@ubuntu.com ding@rastersoft.com tiling-assistant@ubuntu.com
       snapd-search-provider@canonical.com web-search-provider@ubuntu.com snapd-prompting@canonical.com)
APPS=1
for a in "$@"; do
    case $a in
        --no-apps) APPS=0 ;;
        --undo) UNDO=1 ;;
        *) echo "unknown option: $a" >&2; exit 2 ;;
    esac
done

say() { printf '\033[1;31m▸\033[0m %s\n' "$*"; }
[[ $EUID -eq 0 ]] && { echo "Run it as your own user (it asks for sudo itself)." >&2; exit 1; }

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

say "Styling your account"
for f in gtk-3.0/gtk.css gtk-3.0/settings.ini gtk-4.0/gtk.css gtk-4.0/gtk-dark.css gtk-4.0/settings.ini; do
    dst=$HOME/.config/$f
    mkdir -p "$(dirname "$dst")"
    [[ -f $dst && ! -f $dst.before-typhon ]] && cp -- "$dst" "$dst.before-typhon"
    cp -- "/etc/skel/.config/$f" "$dst"
done
cp -rn /etc/skel/.config/gtk-3.0/windows-assets "$HOME/.config/gtk-3.0/" 2>/dev/null || true
cp -rn /etc/skel/.config/gtk-4.0/assets /etc/skel/.config/gtk-4.0/windows-assets "$HOME/.config/gtk-4.0/" 2>/dev/null || true
systemctl --user daemon-reload
systemctl --user enable --now airdrop-byhand.service 2>/dev/null || true

say "Done. Log out and in again to start the Typhon desktop."
