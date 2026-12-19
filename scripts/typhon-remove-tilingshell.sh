#!/bin/bash
# Removes the Tiling Shell extension from this machine (the green traffic-light button keeps its own tiling).
#   sudo bash scripts/typhon-remove-tilingshell.sh      then log out and in
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
U=tilingshell@ferrarodomenico.com
BK=/var/backups/typhon-tilingshell-$(date +%Y%m%d-%H%M%S); mkdir -p "$BK"
for d in /usr/share/gnome-shell/typhon /usr/share/gnome-shell/extensions; do
    [[ -d $d/$U ]] && { cp -a "$d/$U" "$BK/"; rm -rf "$d/$U"; echo "removed $d/$U"; }
done
F=/etc/dconf/db/local.d/10-typhon-desktop
if [[ -f $F ]]; then cp -a "$F" "$BK/"; sed -i "s/'$U', //; s/, '$U'//" "$F"; dconf update; fi
if [[ -n ${SUDO_USER:-} ]]; then
    runuser -u "$SUDO_USER" -- env XDG_RUNTIME_DIR=/run/user/$(id -u "$SUDO_USER") bash -c "
        cur=\$(gsettings get org.gnome.shell enabled-extensions)
        new=\$(echo \"\$cur\" | sed \"s/'$U', //; s/, '$U'//; s/'$U'//\")
        [ \"\$cur\" != \"\$new\" ] && gsettings set org.gnome.shell enabled-extensions \"\$new\" || true"
fi
echo "backup: $BK"; echo "ALL DONE: log out and in"
