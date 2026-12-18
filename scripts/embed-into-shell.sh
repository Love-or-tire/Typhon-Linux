#!/bin/bash
# Typhon: build the desktop components into GNOME Shell itself (run with sudo).
#
# Needs the patched gnome-shell (debian/patches/typhon/builtin-components.patch, version +typhon1), which loads
# every folder in /usr/share/gnome-shell/typhon/ as part of the shell: always on, not an extension, not listed in
# the Extensions app or `gnome-extensions list`, and not possible to switch off.
#
#   sudo scripts/embed-into-shell.sh <staging dir> <dir with the gnome-shell*+typhon1*.deb files>
set -euo pipefail

STAGE="${1:?usage: embed-into-shell.sh <staging dir> <deb dir>}"
DEBS="${2:?usage: embed-into-shell.sh <staging dir> <deb dir>}"
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }

SEXT=/usr/share/gnome-shell/extensions
BUILTIN=/usr/share/gnome-shell/typhon
MODE=/usr/share/gnome-shell/modes/ubuntu.json
BK="/var/backups/typhon-embed-$(date +%Y%m%d-%H%M%S)"
STOCK_VERSION="$(dpkg-query -W -f='${Version}' gnome-shell)"

COMPONENTS=(
  dash-to-dock@micxgx.gmail.com
  sharebyhand@typhon.os
  typhon-window-controls@typhon.os
  typhon-user-theme@typhon.os
  compiz-alike-magic-lamp-effect-typhon@local
  blur-my-shell@aunetx
  tilingshell@ferrarodomenico.com
  ubuntu-appindicators@ubuntu.com
)

mapfile -t DEBFILES < <(find "$DEBS" -maxdepth 1 -name 'gnome-shell*_*+typhon1_*.deb' ! -name '*dbgsym*')
((${#DEBFILES[@]} >= 2)) || { echo "no +typhon1 gnome-shell debs in $DEBS" >&2; exit 1; }
for e in "${COMPONENTS[@]}"; do
  [[ -f "$STAGE/$e/metadata.json" || -f "$SEXT/$e/metadata.json" ]] || { echo "missing $e" >&2; exit 1; }
done

# 1. Backup ---------------------------------------------------------------------------------------
mkdir -p "$BK/extensions"
cp -a "$MODE" "$BK/"
for e in "${COMPONENTS[@]}"; do [[ -d "$SEXT/$e" ]] && cp -a "$SEXT/$e" "$BK/extensions/"; done
[[ -d "$BUILTIN" ]] && cp -a "$BUILTIN" "$BK/typhon-builtin"
echo "$STOCK_VERSION" > "$BK/gnome-shell-version"

# 2. Assemble /usr/share/gnome-shell/typhon ------------------------------------------------------
rm -rf "$BUILTIN.new"
mkdir -p "$BUILTIN.new"
for e in "${COMPONENTS[@]}"; do
  if [[ -d "$STAGE/$e" ]]; then src="$STAGE/$e"; else src="$SEXT/$e"; fi
  cp -a "$src" "$BUILTIN.new/$e"
  find "$BUILTIN.new/$e" \( -name '*.orig' -o -name '*.pre-*' -o -name '*.bak*' -o -name 'README-FIX.txt' \) -delete
  if [[ -d "$BUILTIN.new/$e/schemas" ]]; then glib-compile-schemas "$BUILTIN.new/$e/schemas"; fi
  echo "component $e  <- $src"
done
chown -R root:root "$BUILTIN.new"
chmod -R u=rwX,go=rX "$BUILTIN.new"
rm -rf "$BUILTIN"
mv "$BUILTIN.new" "$BUILTIN"

# 3. Loose copies no package owns go (package-owned ones stay, shadowed by the built-in copy) ---
for e in "${COMPONENTS[@]}"; do
  if [[ -d "$SEXT/$e" ]] && ! dpkg -S "$SEXT/$e" >/dev/null 2>&1; then
    rm -rf "${SEXT:?}/$e"
    echo "removed loose $SEXT/$e"
  fi
done

# 4. The mode no longer lists them: the shell turns them on itself -------------------------------
python3 - "$MODE" <<'PY'
import json, sys
path = sys.argv[1]
mode = json.load(open(path))
mode["enabledExtensions"] = []
open(path, "w").write(json.dumps(mode, indent=4) + "\n")
PY

# 5. Patched gnome-shell, held so an Ubuntu update does not replace it ---------------------------
apt-get install -y --allow-downgrades "${DEBFILES[@]}"
apt-mark hold gnome-shell gnome-shell-common gnome-shell-extension-prefs >/dev/null

# Undo ---------------------------------------------------------------------------------------------
cat > "$BK/UNDO.sh" <<EOF
#!/bin/bash
# Undo embed-into-shell.sh (sudo), then log out and in.
set -e
apt-mark unhold gnome-shell gnome-shell-common gnome-shell-extension-prefs
apt-get install -y --allow-downgrades gnome-shell=$STOCK_VERSION gnome-shell-common=$STOCK_VERSION gnome-shell-extension-prefs=$STOCK_VERSION
cp -a "$BK/extensions/." "$SEXT/"
cp -a "$BK/$(basename "$MODE")" "$MODE"
rm -rf "$BUILTIN"
[[ -d "$BK/typhon-builtin" ]] && cp -a "$BK/typhon-builtin" "$BUILTIN"
echo undone
EOF
chmod +x "$BK/UNDO.sh"
echo "Done. Backup + UNDO.sh: $BK"
echo "Log out and back in."
