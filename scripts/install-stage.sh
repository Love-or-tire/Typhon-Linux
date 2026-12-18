#!/bin/bash
# Install edited extensions from a staging folder into /usr/share (run with sudo), and Typhon's emoji picker
# into /usr/local/bin. Backs up what it replaces to /var/backups/typhon-stage-<time>/ with an UNDO.sh.
#
#   sudo scripts/install-stage.sh <staging dir> [target dir, default /usr/share/gnome-shell/extensions]
set -euo pipefail

STAGE="${1:?usage: install-stage.sh <staging dir>}"
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
USER_NAME="${SUDO_USER:-phuc}"
USER_HOME="$(getent passwd "$USER_NAME" | cut -d: -f6)"
SEXT="${2:-/usr/share/gnome-shell/extensions}"   # or /usr/share/gnome-shell/typhon (built-in components)
BK="/var/backups/typhon-stage-$(date +%Y%m%d-%H%M%S)"
PICKER_SRC="$USER_HOME/.local/bin/typhon-emoji-picker"
PICKER=/usr/local/bin/typhon-emoji-picker

mkdir -p "$BK"
mapfile -t EXTS < <(find "$STAGE" -mindepth 2 -maxdepth 2 -name metadata.json -printf '%h\n' | xargs -n1 basename)
((${#EXTS[@]})) || { echo "no extensions in $STAGE" >&2; exit 1; }

for e in "${EXTS[@]}"; do
  [[ -d "$SEXT/$e" ]] && cp -a "$SEXT/$e" "$BK/"
  rm -rf "${SEXT:?}/$e.new"
  cp -a "$STAGE/$e" "$SEXT/$e.new"
  find "$SEXT/$e.new" \( -name '*.orig' -o -name '*.pre-*' -o -name '*.bak*' -o -name 'README-FIX.txt' \) -delete
  [[ -d "$SEXT/$e.new/schemas" ]] && glib-compile-schemas "$SEXT/$e.new/schemas"
  chown -R root:root "$SEXT/$e.new"
  chmod -R u=rwX,go=rX "$SEXT/$e.new"
  rm -rf "${SEXT:?}/$e"
  mv "$SEXT/$e.new" "$SEXT/$e"
  echo "installed $e"
done

if [[ -f "$PICKER_SRC" ]]; then
  [[ -f "$PICKER" ]] && cp -a "$PICKER" "$BK/"
  install -m 755 -o root -g root "$PICKER_SRC" "$PICKER"
  echo "installed $PICKER"
fi

cat > "$BK/UNDO.sh" <<EOF
#!/bin/bash
# Undo install-stage.sh (sudo), then log out and in.
set -e
for e in ${EXTS[*]}; do rm -rf "$SEXT/\$e"; [[ -d "$BK/\$e" ]] && cp -a "$BK/\$e" "$SEXT/"; done
if [[ -f "$BK/typhon-emoji-picker" ]]; then cp -a "$BK/typhon-emoji-picker" "$PICKER"; else rm -f "$PICKER"; fi
echo undone
EOF
chmod +x "$BK/UNDO.sh"
echo "Done. Backup + UNDO.sh: $BK"
