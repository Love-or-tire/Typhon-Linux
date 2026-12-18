#!/bin/bash
# One Settings app (gnome-control-center +typhon5) + window controls (yellow grey when filled, Chrome mask).
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
HERE="$(dirname "$(readlink -f "$0")")"
V=50.3-0ubuntu0.3+typhon5
D=/home/phuc/typhon-apps
PKGS=(gnome-control-center gnome-control-center-data gnome-control-center-faces)
apt-mark unhold "${PKGS[@]}" >/dev/null || true
apt-get install -y --allow-downgrades \
    "$D/gnome-control-center_${V}_amd64.deb" "$D/gnome-control-center-data_${V}_all.deb" "$D/gnome-control-center-faces_${V}_all.deb"
apt-mark hold "${PKGS[@]}" >/dev/null
bash "$HERE/install-stage.sh" /home/phuc/typhon-archive/stages/typhon-stage-20261218-h /usr/share/gnome-shell/typhon
echo "ALL DONE"
