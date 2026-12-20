#!/usr/bin/env bash
# Installs the one-click repair (GRUB menu entry + boot service) and the patched Help app (yelp).
#   sudo bash scripts/typhon-install-help.sh [directory with the yelp .deb files]
# Everything it replaces or removes is kept in /var/backups/typhon-help-<time>/ with an UNDO.sh next to it.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "Run with sudo." >&2; exit 1; }

SRC=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
DEB_DIR=${1:-/home/${SUDO_USER:-root}/typhon-apps/yelp}
BK=/var/backups/typhon-help-$(date +%Y%m%d-%H%M%S)
mkdir -p "$BK/removed"
: > "$BK/files.list"

# source -> destination, mode
FILES=(
    "core/system/repair/typhon-help|/usr/local/bin/typhon-help|755"
    "core/system/repair/typhon-boot-repair|/usr/libexec/typhon/boot-repair|755"
    "core/system/repair/42_typhon|/etc/grub.d/42_typhon|755"
    "core/system/repair/typhon-boot-repair.target|/etc/systemd/system/typhon-boot-repair.target|644"
    "core/system/repair/typhon-boot-repair.service|/etc/systemd/system/typhon-boot-repair.service|644"
    "core/system/repair/io.typhon.help.boot-repair.policy|/usr/share/polkit-1/actions/io.typhon.help.boot-repair.policy|644"
)
for entry in "${FILES[@]}"; do
    IFS='|' read -r rel dst mode <<< "$entry"
    [[ -f $SRC/$rel ]] || { echo "missing $rel" >&2; exit 1; }
    if [[ -e $dst ]]; then
        mkdir -p "$BK/old$(dirname "$dst")"; cp -a "$dst" "$BK/old$dst"; echo "old $dst" >> "$BK/files.list"
    else
        echo "new $dst" >> "$BK/files.list"
    fi
    install -Dm"$mode" "$SRC/$rel" "$dst"
    echo "installed $dst"
done
if [[ ! -e /usr/local/bin/typhon-repair ]]; then
    echo "new /usr/local/bin/typhon-repair" >> "$BK/files.list"
fi
ln -sf /usr/local/bin/typhon-help /usr/local/bin/typhon-repair
echo "linked /usr/local/bin/typhon-repair -> /usr/local/bin/typhon-help"

# The extras this replaces move into the backup folder (nothing is deleted).
for extra in /usr/libexec/typhon/tyhelp.py \
             /usr/share/applications/io.typhon.Help.desktop \
             /usr/share/applications/tyhelp.desktop \
             /usr/local/share/applications/org.gnome.Yelp.desktop; do
    [[ -e $extra ]] || continue
    mkdir -p "$BK/removed$(dirname "$extra")"
    mv "$extra" "$BK/removed$extra"
    echo "gone $extra" >> "$BK/files.list"
    echo "moved away $extra"
done

# typhon:// links open the Help app on its Typhon page.
LINK=/usr/share/applications/typhon-repair-link.desktop
if [[ -f $LINK ]]; then
    mkdir -p "$BK/old$(dirname "$LINK")"; cp -a "$LINK" "$BK/old$LINK"; echo "old $LINK" >> "$BK/files.list"
    sed -i 's|^Exec=.*|Exec=yelp typhon:|' "$LINK"
fi

# The patched Help app.
OLD_YELP=$(dpkg-query -W -f='${Version}' yelp 2>/dev/null || true)
shopt -s nullglob
debs=("$DEB_DIR"/yelp_*typhon*_amd64.deb "$DEB_DIR"/libyelp-1-0_*typhon*_amd64.deb)
if (( ${#debs[@]} )); then
    echo "yelp-old-version $OLD_YELP" >> "$BK/files.list"
    apt-get install -y --allow-downgrades "${debs[@]}"
else
    echo "No patched yelp .deb in $DEB_DIR: the repair is installed, the Help page is not." >&2
fi

cat > "$BK/UNDO.sh" <<UNDO
#!/bin/bash
# Undo typhon-install-help.sh (the old yelp, if it was replaced, comes back from the Ubuntu archive).
set -e
while read -r kind path; do
    case "\$kind" in
        old) cp -a "$BK/old\$path" "\$path" ;;
        new) rm -f "\$path" ;;
        gone) mkdir -p "\$(dirname "\$path")"; cp -a "$BK/removed\$path" "\$path" ;;
        yelp-old-version) [[ -n "\$path" ]] && apt-get install -y --allow-downgrades "yelp=\$path" "libyelp-1-0=\$path" || true ;;
    esac
done < "$BK/files.list"
systemctl daemon-reload; update-grub; update-desktop-database /usr/share/applications 2>/dev/null || true
echo undone
UNDO
chmod +x "$BK/UNDO.sh"

systemctl daemon-reload
systemctl enable typhon-boot-repair.service
update-grub
update-desktop-database /usr/share/applications 2>/dev/null || true
echo "Done. Backup + UNDO.sh: $BK"
