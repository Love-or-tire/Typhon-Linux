#!/usr/bin/env bash
# Restore a backup made by 00-backup-config.sh. Run from a TTY (Ctrl+Alt+F3) if the desktop is locked.
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "run with sudo" >&2; exit 1; }
src="${1:?usage: $0 <backup-dir>}"; user="${SUDO_USER:-$(logname)}"; home=$(getent passwd "$user" | cut -d: -f6)
( cd "$src" && sha256sum -c SHA256SUMS )
tar -xzf "$src/etc.tgz" -C /
sudo -u "$user" tar -xzf "$src/home.tgz" -C "$home"
glib-compile-schemas /usr/share/glib-2.0/schemas || true
dconf update || true
echo "restored from $src; log out and back in."
