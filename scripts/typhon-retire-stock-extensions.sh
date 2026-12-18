#!/bin/bash
# Take every loose GNOME extension out of /usr/share/gnome-shell/extensions: Ubuntu's stock ones and the
# copies of what is now built into the shell (/usr/share/gnome-shell/typhon). Package-owned files are
# moved with dpkg-divert, so apt upgrades keep them out too. UNDO.sh puts them back.
#
#   sudo bash scripts/typhon-retire-stock-extensions.sh
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }

SEXT=/usr/share/gnome-shell/extensions
OFF=/usr/share/gnome-shell/extensions-retired
BK="/var/backups/typhon-retire-$(date +%Y%m%d-%H%M%S)"
RETIRE=(
    ding@rastersoft.com                   # desktop icons (Ubuntu)
    snapd-prompting@canonical.com
    snapd-search-provider@canonical.com
    web-search-provider@ubuntu.com
    blur-my-shell@aunetx                  # built in: /usr/share/gnome-shell/typhon
    typhon-user-theme@typhon.os           # built in
    ubuntu-appindicators@ubuntu.com       # built in
)

mkdir -p "$BK" "$OFF"
{ echo '#!/bin/bash'; echo 'set -e'; } > "$BK/UNDO.sh"

for uuid in "${RETIRE[@]}"; do
    src="$SEXT/$uuid"
    undo=()
    [[ -d $src ]] || { echo "skip $uuid (not there)"; continue; }
    # every file of the extension a package owns gets a diversion; then the folder moves
    while IFS= read -r f; do
        rel="${f#"$src"/}"
        dst="$OFF/$uuid/$rel"
        if dpkg -S "$f" >/dev/null 2>&1; then
            mkdir -p "$(dirname "$dst")"
            dpkg-divert --local --rename --divert "$dst" --add "$f" >/dev/null
            undo+=("dpkg-divert --no-rename --remove '$f'")
        fi
    done < <(find "$src" -type f)
    if [[ -d $src ]]; then
        mkdir -p "$OFF/$uuid"
        cp -a "$src/." "$OFF/$uuid/"
        rm -rf "$src"
    fi
    # undo: files back first, then drop the diversions without moving anything
    echo "mkdir -p '$src' && cp -a '$OFF/$uuid/.' '$src/'" >> "$BK/UNDO.sh"
    printf '%s\n' "${undo[@]}" >> "$BK/UNDO.sh"
    echo "retired $uuid"
done
chmod +x "$BK/UNDO.sh"
echo "Done. UNDO: sudo $BK/UNDO.sh"
