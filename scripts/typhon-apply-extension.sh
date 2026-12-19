#!/bin/bash
# Put the current Dynamic Island and window-controls extensions from this repo on this machine (backup first).
#   sudo bash scripts/typhon-apply-extension.sh      then log out and in (GNOME Shell loads extensions at login)
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
REPO="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
D=/usr/share/gnome-shell/typhon
BK=/var/backups/typhon-extensions-$(date +%Y%m%d-%H%M%S); mkdir -p "$BK"
for e in sharebyhand@typhon.os typhon-window-controls@typhon.os; do
    [[ -d $D/$e ]] && cp -a "$D/$e" "$BK/"
    rm -rf "$D/$e"; cp -a "$REPO/core/desktop/extensions/$e" "$D/$e"; chown -R root:root "$D/$e"
done
glib-compile-schemas "$D/sharebyhand@typhon.os/schemas"
echo "backup: $BK"; echo "ALL DONE: log out and in"
