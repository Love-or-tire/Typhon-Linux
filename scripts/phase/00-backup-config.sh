#!/usr/bin/env bash
# Phase 0: snapshot everything that can lock you out (PAM, GDM, GNOME, session, fprintd, keyrings)
# BEFORE any phase-1/2 change. Restore with: scripts/phase/00-restore-config.sh <backup-dir>
# Needs root for /etc. Never prints or stores passwords.
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "run with sudo" >&2; exit 1; }
user="${SUDO_USER:?run via sudo}"; home=$(getent passwd "$user" | cut -d: -f6)
dest="${1:-/var/backups/typhon-phase/$(date +%Y%m%d-%H%M%S)}"
mkdir -p "$dest"; chmod 700 "$dest"
tar --ignore-failed-read -czf "$dest/etc.tgz" -C / \
  etc/pam.d etc/security etc/gdm3 etc/dconf etc/xdg etc/fprintd.conf etc/polkit-1 \
  etc/systemd/system etc/environment etc/default/grub usr/share/glib-2.0/schemas 2>/dev/null
tar --ignore-failed-read -czf "$dest/home.tgz" -C "$home" \
  .config/dconf .config/autostart .config/systemd .local/share/gnome-shell \
  .local/share/keyrings .config/gtk-3.0 .config/gtk-4.0 .config/mimeapps.list \
  .local/share/applications 2>/dev/null
chown -R "$user": "$dest/home.tgz"
sudo -u "$user" dconf dump / 2>/dev/null | tee "$dest/dconf.ini" >/dev/null || true
dpkg --get-selections > "$dest/packages.txt"
systemctl list-unit-files --state=enabled > "$dest/enabled-units.txt"
sudo -u "$user" env XDG_RUNTIME_DIR="/run/user/$(id -u "$user")" systemctl --user list-unit-files --state=enabled 2>/dev/null | tee "$dest/enabled-user-units.txt" >/dev/null || true
( cd "$dest" && sha256sum * > SHA256SUMS )
echo "backup ok: $dest"
echo "RULE: before touching PAM keep a second root shell/TTY open and test with 'sudo -k; sudo true' in a NEW session."
