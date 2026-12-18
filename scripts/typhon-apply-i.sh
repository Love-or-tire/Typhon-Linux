#!/bin/bash
# Top bar all uranium green; layout popups show only the Typhon logo.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
HERE="$(dirname "$(readlink -f "$0")")"
bash "$HERE/install-stage.sh" /home/phuc/typhon-archive/stages/typhon-stage-20261218-i /usr/share/gnome-shell/typhon
echo "ALL DONE"
