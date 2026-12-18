#!/bin/bash
# Typhon: make the macOS UI part of the system itself (run with sudo).
#
#  1. Backs up everything it touches to /var/backups/typhon-step-root-<time>/ (with an UNDO.sh).
#  2. Diverts Ubuntu's shell mode (dpkg-divert, so package updates cannot put it back) and writes Typhon's:
#     the mode's extensions are part of the shell, on in every session.
#  3. Installs the user-level extensions (Dash to Dock, patched Dynamic Island, window controls, magic lamp,
#     user theme) into /usr/share, and moves their user copies aside so the system copy is the only one.
#  4. Takes out the replaced ones: Typhon's old Ubuntu-Dock fork, Vitals, the stock magic lamp.
#
# Packages are NOT removed: gnome-shell-ubuntu-extensions is required by ubuntu-session (the login
# session itself) and by typhon-desktop; removing it would leave no session to log into.
#
#   sudo scripts/apply-root-ui.sh            # apply
#   sudo scripts/apply-root-ui.sh --dry-run  # print what it would do
set -euo pipefail

DRY=0
[[ "${1:-}" == "--dry-run" ]] && DRY=1
run() { if ((DRY)); then echo "+ $*"; else "$@"; fi; }

[[ $EUID -eq 0 || $DRY -eq 1 ]] || { echo "run with sudo" >&2; exit 1; }

USER_NAME="${SUDO_USER:-phuc}"
USER_HOME="$(getent passwd "$USER_NAME" | cut -d: -f6)"
UEXT="$USER_HOME/.local/share/gnome-shell/extensions"
SEXT=/usr/share/gnome-shell/extensions
MODES=/usr/share/gnome-shell/modes
BK="/var/backups/typhon-step-root-$(date +%Y%m%d-%H%M%S)"

INSTALL=(
  dash-to-dock@micxgx.gmail.com
  sharebyhand@typhon.os
  typhon-window-controls@typhon.os
  compiz-alike-magic-lamp-effect-typhon@local
  typhon-user-theme@typhon.os
)
RETIRE=(
  typhon-dock@typhon.os
  Vitals@CoreCoding.com
  compiz-alike-magic-lamp-effect@hermes83.github.com
)
MODE_EXTENSIONS=(
  "${INSTALL[@]}"
  blur-my-shell@aunetx
  tilingshell@ferrarodomenico.com
  ubuntu-appindicators@ubuntu.com
)

for e in "${INSTALL[@]}"; do
  [[ -f "$UEXT/$e/metadata.json" || -f "$SEXT/$e/metadata.json" ]] || { echo "missing extension $e" >&2; exit 1; }
done

# 1. Backup ---------------------------------------------------------------------------------------
run mkdir -p "$BK/system-extensions" "$BK/user-extensions" "$BK/modes"
run cp -a "$MODES/." "$BK/modes/"
for e in "${INSTALL[@]}" "${RETIRE[@]}"; do
  [[ -e "$SEXT/$e" ]] && run cp -a "$SEXT/$e" "$BK/system-extensions/"
done

# 2. Shell mode -----------------------------------------------------------------------------------
if ! dpkg-divert --list "$MODES/ubuntu.json" | grep -q typhon; then
  run dpkg-divert --package typhon-local --rename --divert "$MODES/ubuntu.json.distrib" --add "$MODES/ubuntu.json"
fi
SRC_MODE="$MODES/ubuntu.json.distrib"
((DRY)) && [[ ! -f "$SRC_MODE" ]] && SRC_MODE="$MODES/ubuntu.json"
NEW_MODE="$(python3 - "$SRC_MODE" "${MODE_EXTENSIONS[@]}" <<'PY'
import json, sys
mode = json.load(open(sys.argv[1]))       # keep Ubuntu's theme resources and flags
mode["enabledExtensions"] = sys.argv[2:]
print(json.dumps(mode, indent=4))
PY
)"
if ((DRY)); then echo "+ write $MODES/ubuntu.json:"; echo "$NEW_MODE"; else
  printf '%s\n' "$NEW_MODE" > "$MODES/ubuntu.json"; chmod 644 "$MODES/ubuntu.json"
fi

# 3. Install into /usr/share ----------------------------------------------------------------------
for e in "${INSTALL[@]}"; do
  if [[ -d "$UEXT/$e" ]]; then
    run rm -rf "$SEXT/$e.new"
    run cp -a "$UEXT/$e" "$SEXT/$e.new"
    if ((DRY)); then echo "+ strip *.orig *.pre-* *.bak* README-FIX.txt from $e"; else
      find "$SEXT/$e.new" \( -name '*.orig' -o -name '*.pre-*' -o -name '*.bak*' -o -name 'README-FIX.txt' \) -delete
    fi
    [[ -d "$SEXT/$e.new/schemas" ]] && run glib-compile-schemas "$SEXT/$e.new/schemas"
    run chown -R root:root "$SEXT/$e.new"
    run chmod -R u=rwX,go=rX "$SEXT/$e.new"
    run rm -rf "$SEXT/$e"
    run mv "$SEXT/$e.new" "$SEXT/$e"
    run mv "$UEXT/$e" "$BK/user-extensions/"
  fi
done
# The old dock fork's user-level override too.
[[ -d "$UEXT/typhon-dock@typhon.os" ]] && run mv "$UEXT/typhon-dock@typhon.os" "$BK/user-extensions/"

# 4. Retire replaced extensions -------------------------------------------------------------------
for e in "${RETIRE[@]}"; do
  [[ -e "$SEXT/$e" ]] && run rm -rf "$SEXT/$e"
done

((DRY)) || chown -R "$USER_NAME:" "$BK/user-extensions"

# Undo ---------------------------------------------------------------------------------------------
if ((DRY)); then echo "+ write $BK/UNDO.sh"; else
cat > "$BK/UNDO.sh" <<EOF
#!/bin/bash
# Undo apply-root-ui.sh (sudo), then log out and in.
set -e
rm -f "$MODES/ubuntu.json"
dpkg-divert --package typhon-local --rename --remove "$MODES/ubuntu.json"
for e in ${INSTALL[*]} ${RETIRE[*]}; do rm -rf "$SEXT/\$e"; done
cp -a "$BK/system-extensions/." "$SEXT/"
cp -a "$BK/user-extensions/." "$UEXT/" && chown -R $USER_NAME: "$UEXT"
echo undone
EOF
chmod +x "$BK/UNDO.sh"; fi

echo "Done. Backup + UNDO.sh: $BK"
echo "Log out and back in to load the new shell mode."
