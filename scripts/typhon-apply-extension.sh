#!/bin/bash
# Put the current Dynamic Island, window-controls, gestures/theme (dock look included) and blur extensions from this repo on this machine (backup first).
#   sudo bash scripts/typhon-apply-extension.sh      then log out and in (GNOME Shell loads extensions at login)
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
REPO="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
D=/usr/share/gnome-shell/typhon
BK=/var/backups/typhon-extensions-$(date +%Y%m%d-%H%M%S); mkdir -p "$BK"
for e in sharebyhand@typhon.os typhon-window-controls@typhon.os typhon-user-theme@typhon.os typhon-greeter-island@typhon.os blur-my-shell@aunetx; do
    [[ -d $D/$e ]] && cp -a "$D/$e" "$BK/"
    rm -rf "$D/$e"; cp -a "$REPO/core/desktop/extensions/$e" "$D/$e"; chown -R root:root "$D/$e"
    if [[ -d $D/$e/schemas ]]; then glib-compile-schemas "$D/$e/schemas"; fi
done
# Antigravity from typhon-install-apps.sh: its tool bar makes room for the three buttons. One in a home is its user's to change.
python3 "$D/typhon-window-controls@typhon.os/antigravity-titlebar.py" /opt/antigravity || true
# Its minimize effect kept the theme's own macOS genie from running.
OLD=$D/compiz-alike-magic-lamp-effect-typhon@local
if [[ -d $OLD ]]; then mv "$OLD" "$BK/"; fi
echo "backup: $BK"; echo "ALL DONE: log out and in"
