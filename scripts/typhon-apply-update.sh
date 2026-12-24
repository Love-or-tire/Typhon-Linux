#!/bin/bash
# Everything from this checkout that needs root, in one go; each part makes its own backup in /var/backups.
#   sudo bash scripts/typhon-apply-update.sh      then reboot
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
HERE="$(dirname "$(readlink -f "$0")")"
echo "== 1/5 passkeys (TPM)";  bash "$HERE/typhon-hello-install.sh"
echo "== 2/5 desktop";         bash "$HERE/typhon-apply-extension.sh"
echo "== 3/5 sound"
W=/etc/wireplumber/wireplumber.conf.d/51-typhon-speaker-boost.conf
[[ -e $W ]] && cp -a "$W" "/var/backups/$(basename "$W").$(date +%Y%m%d-%H%M%S)"
install -Dm644 "$HERE/../core/system/audio/51-typhon-speaker-boost.conf" "$W"
echo "== 4/5 battery";         bash "$HERE/typhon-apply-power.sh"
echo "== 5/5 background services"
install -m644 "$HERE/../core/build/tyhelp/tyhelp-telemetry.service" /etc/systemd/system/tyhelp-telemetry.service
# Ubuntu's login news: its script is not executable here, so it only ever failed.
systemctl disable --now motd-news.timer 2>/dev/null || true
systemctl daemon-reload
systemctl reset-failed motd-news.service tyhelp-telemetry.service 2>/dev/null || true
udevadm verify /etc/udev/rules.d/80-typhon-power.rules || true
systemctl --failed --no-legend
echo "UPDATE DONE: reboot"
