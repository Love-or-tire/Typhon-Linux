#!/bin/bash
# Window controls (yellow minimizes in fullscreen) + drop the duplicate Share ByHand item in Files.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
HERE="$(dirname "$(readlink -f "$0")")"
bash "$HERE/install-stage.sh" /home/phuc/typhon-archive/stages/typhon-stage-20261218-h /usr/share/gnome-shell/typhon
DUP=/usr/share/nautilus-python/extensions/typhon-sharebyhand.py
if [[ -f $DUP ]]; then
    BK="/var/backups/typhon-nautilus-$(date +%Y%m%d-%H%M%S)"; mkdir -p "$BK"; mv "$DUP" "$BK/"
    echo "moved duplicate $DUP -> $BK (undo: sudo mv $BK/typhon-sharebyhand.py $DUP)"
fi
echo "ALL DONE"
