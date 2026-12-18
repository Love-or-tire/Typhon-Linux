#!/bin/bash
# One sudo, everything: the patched gnome-shell (+typhon2) and the staged built-in components.
#
#   sudo bash scripts/typhon-apply-all.sh
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }

HERE="$(dirname "$(readlink -f "$0")")"
DEBS=/home/phuc/typhon-b1-build
STAGE=/home/phuc/typhon-archive/stages/typhon-stage-20261218-f
VERSION=50.1-0ubuntu1.5+typhon3

mapfile -t FILES < <(find "$DEBS" -maxdepth 1 -name "gnome-shell*_${VERSION}_*.deb" ! -name '*dbgsym*')
((${#FILES[@]} >= 3)) || { echo "gnome-shell $VERSION debs missing in $DEBS" >&2; exit 1; }

echo "== gnome-shell $VERSION"
apt-mark unhold gnome-shell gnome-shell-common gnome-shell-extension-prefs >/dev/null
apt-get install -y --allow-downgrades "${FILES[@]}"
apt-mark hold gnome-shell gnome-shell-common gnome-shell-extension-prefs >/dev/null

echo "== built-in components"
bash "$HERE/install-stage.sh" "$STAGE" /usr/share/gnome-shell/typhon

echo
echo "ALL DONE. Log out and back in."
