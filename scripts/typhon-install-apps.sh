#!/bin/bash
# Typhon Linux, everything in ONE short command (desktop if missing + Chrome + Claude Desktop + 59 apt apps +
# Zalo, Zalo 2, Zoom, Antigravity, Dynamic Island daemon, Ghidra, jadx, Claude Code, asar, nuclei,
# Typhon Office Electron, Web apps & Electron/Chrome GPU flags — zero personal data):
#   sudo typhon-install                                                          (on the Typhon light ISO)
#   curl -fsSL typhon-linux.typhon-linux-1.workers.dev/a | sudo bash             (anywhere: ISO or stock Ubuntu)
#   ... | sudo bash -s -- base zalo zoom antigravity isle extras                 (pick some)
#   sudo bash typhon-install-apps.sh --undo
# Every download is checked against SHA256SUMS before anything is unpacked. Nothing of yours is uploaded.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
REPO=Love-or-tire/Typhon-Linux; TAG=apps-v1
BASE="https://github.com/$REPO/releases/download/$TAG"
say() { printf '\n\033[1;36m== %s\033[0m\n' "$*"; }

if [[ ${1:-} == --undo ]]; then
    apt-get remove -y zoom >/dev/null 2>&1 || true
    rm -rf /opt/zalo /opt/antigravity
    rm -f /usr/local/bin/zalo /usr/local/bin/zalo-2 /usr/local/bin/antigravity \
          /usr/share/applications/{zalo,zalo-2,antigravity}.desktop \
          /usr/local/bin/isled /usr/local/bin/isle-shelf /usr/local/bin/isle-whisper /usr/local/bin/isle-charge-limit \
          /usr/local/bin/isle-setup-voice /etc/systemd/user/isled.service /usr/share/dbus-1/services/io.github.zickrian.isle.*.service
    curl -fsSL "https://github.com/$REPO/releases/latest/download/typhon-install-extras.sh" | bash -s -- --undo || true
    echo "removed (your Zalo and Antigravity data in ~/.config is untouched)"; exit 0
fi

want=("$@"); (( ${#want[@]} )) || want=(base zalo zoom antigravity isle extras)
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT; cd "$W"
command -v zstd >/dev/null || apt-get install -y zstd >/dev/null
curl -fsSL "$BASE/SHA256SUMS" -o SHA256SUMS

fetch() {   # fetch FILE: download with resume, verify, keep in $W
    local f=$1
    curl -fL --retry 5 --retry-delay 3 -C - "$BASE/$f" -o "$f"
    grep " $f\$" SHA256SUMS | sha256sum -c - >/dev/null || { echo "CHECKSUM MISMATCH: $f" >&2; exit 1; }
}

for app in "${want[@]}"; do
    case $app in
    base)
        if [[ -d /usr/share/gnome-shell/typhon || -d /usr/share/gnome-shell/extensions/typhon-window-controls@typhon.os ]]; then
            say "Typhon base apps (Chrome, Claude Desktop, 59 apt apps, patched GNOME Shell/Settings/Help)"
            curl -fsSL "https://github.com/$REPO/releases/latest/download/typhon-install.sh" | SUDO_USER="${SUDO_USER:-root}" bash -s -- --apps-only
        else
            say "Typhon desktop look + base apps (Chrome, Claude Desktop, 59 apt apps, fingerprint & GTK/Zsh styling)"
            curl -fsSL "https://github.com/$REPO/releases/latest/download/typhon-install.sh" | SUDO_USER="${SUDO_USER:-root}" bash
        fi ;;
    zalo)
        say "Zalo (and Zalo 2 for a second account)"
        fetch zalo-26.12.10-linux-x64.tar.zst
        rm -rf /opt/zalo; mkdir -p /opt/zalo
        tar --zstd -xf zalo-26.12.10-linux-x64.tar.zst -C /opt/zalo --strip-components=1 --no-same-owner
        chmod -R a+rX /opt/zalo   # folders in the archive are closed to everybody but the owner, now root
        cat > /usr/local/bin/zalo <<'EOF'
#!/usr/bin/env bash
export APPDIR=/opt/zalo
exec "$APPDIR/AppRun" --no-sandbox --class=Zalo --disable-features=GlobalShortcutsPortal,GlobalShortcutsPortalPreferredTrigger "$@"
EOF
        cat > /usr/local/bin/zalo-2 <<'EOF'
#!/usr/bin/env bash
export APPDIR=/opt/zalo
export XDG_CONFIG_HOME="$HOME/.config/zalo-2"
mkdir -p "$XDG_CONFIG_HOME"
exec "$APPDIR/AppRun" --no-sandbox --ozone-platform=x11 --user-data-dir="$XDG_CONFIG_HOME/Zalo" --class=Zalo2 "$@"
EOF
        chmod 755 /usr/local/bin/zalo /usr/local/bin/zalo-2
        for p in "zalo:Zalo:Zalo" "zalo-2:Zalo 2:Zalo2"; do
            IFS=: read -r id nm cls <<<"$p"
            printf '[Desktop Entry]\nName=%s\nExec=/usr/local/bin/%s %%U\nIcon=zalo\nTerminal=false\nType=Application\nCategories=Network;\nStartupWMClass=%s\n' "$nm" "$id" "$cls" > "/usr/share/applications/$id.desktop"
        done ;;
    zoom)
        say "Zoom (the official, unmodified .deb; apt pulls its libraries)"
        fetch zoom_amd64.deb
        apt-get install -y ./zoom_amd64.deb ;;
    antigravity)
        say "Antigravity"
        fetch antigravity-linux-x64.tar.zst
        rm -rf /opt/antigravity; mkdir -p /opt/antigravity
        tar --zstd -xf antigravity-linux-x64.tar.zst -C /opt/antigravity --strip-components=1 --no-same-owner
        chmod -R a+rX /opt/antigravity
        t=/usr/share/gnome-shell/typhon/typhon-window-controls@typhon.os/antigravity-titlebar.py
        if [[ -f $t ]]; then python3 "$t" /opt/antigravity || true; fi   # room for the desktop's three buttons
        printf '#!/usr/bin/env bash\nexec /opt/antigravity/antigravity --no-sandbox "$@"\n' > /usr/local/bin/antigravity
        chmod 755 /usr/local/bin/antigravity
        printf '[Desktop Entry]\nName=Antigravity\nExec=/usr/local/bin/antigravity %%U\nIcon=antigravity\nTerminal=false\nType=Application\nCategories=Development;IDE;\nStartupWMClass=Antigravity\n' > /usr/share/applications/antigravity.desktop ;;
    isle)
        say "Dynamic Island daemon (isled, GPL-3.0, from the upstream Isle release; the GNOME extension is NOT installed)"
        fetch isle-1.8.6-x86_64-linux.tar.gz
        tar -xzf isle-1.8.6-x86_64-linux.tar.gz
        d=isle-1.8.6-x86_64-linux
        install -m755 $d/bin/isled $d/bin/isle-shelf $d/bin/isle-whisper /usr/local/bin/
        install -m755 $d/scripts/isle-charge-limit /usr/local/bin/isle-charge-limit
        install -m755 $d/scripts/setup-voice.sh /usr/local/bin/isle-setup-voice
        mkdir -p /etc/systemd/user /usr/share/dbus-1/services
        sed 's|@BINDIR@|/usr/local/bin|' $d/data/isled.service > /etc/systemd/user/isled.service
        for s in Daemon ShelfWindow; do
            sed 's|@BINDIR@|/usr/local/bin|' $d/data/io.github.zickrian.isle.$s.service > /usr/share/dbus-1/services/io.github.zickrian.isle.$s.service
        done
        systemctl --global enable isled.service >/dev/null 2>&1 || true ;;
    extras)
        say "apt tools and Electron/dev apps (Ghidra, jadx, Claude Code, asar, nuclei, Typhon Office, web apps)"
        curl -fsSL "https://github.com/$REPO/releases/latest/download/typhon-install-extras.sh" | SUDO_USER="${SUDO_USER:-root}" bash ;;
    *) echo "unknown app: $app (base, zalo, zoom, antigravity, isle, extras)" >&2; exit 1 ;;
    esac
done
echo; echo "ALL DONE"
