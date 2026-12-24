#!/bin/bash
# Everything from this checkout that needs root, in one go; each part makes its own backup in /var/backups.
#   sudo bash scripts/typhon-apply-update.sh      then reboot
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
HERE="$(dirname "$(readlink -f "$0")")"
echo "== 1/4 passkeys (TPM)";  bash "$HERE/typhon-hello-install.sh"
echo "== 2/4 desktop";         bash "$HERE/typhon-apply-extension.sh"
echo "== 3/4 sound"
W=/etc/wireplumber/wireplumber.conf.d/51-typhon-speaker-boost.conf
[[ -e $W ]] && cp -a "$W" "/var/backups/$(basename "$W").$(date +%Y%m%d-%H%M%S)"
install -Dm644 "$HERE/../core/system/audio/51-typhon-speaker-boost.conf" "$W"
echo "== 4/4 battery";         bash "$HERE/typhon-apply-power.sh"
echo "UPDATE DONE: reboot"
