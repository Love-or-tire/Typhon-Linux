#!/bin/bash
# Put "Share ByHand" in Chrome's right-click menu: the extension is installed by policy, next to uBlock.
# Undo: restore /var/backups/typhon-chrome-<time>/ and remove /usr/share/typhon/chrome.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
HERE="$(dirname "$(readlink -f "$0")")"
DIST="$HERE/../core/desktop/chrome/dist"
POL=/etc/opt/chrome/policies/managed
ID=aechlimadfcpfgokpklknpcanlddkklb

BK=/var/backups/typhon-chrome-$(date +%Y%m%d-%H%M%S)
mkdir -p "$BK"
cp -a "$POL" "$BK/"

install -d -m 755 /usr/share/typhon/chrome
install -m 644 "$DIST/sharebyhand.crx" "$DIST/updates.xml" /usr/share/typhon/chrome/

# One force-install list for every extension: Chrome takes a policy from one file only.
# The version in the query makes Chrome see a new update source and check it at once (it can sit on an old
# version for hours otherwise); the file scheme ignores the query.
VER=$(grep -o "version='[^']*'" "$DIST/updates.xml" | tail -1 | cut -d"'" -f2)
python3 - "$POL/typhon-adblock.json" "$ID;file:///usr/share/typhon/chrome/updates.xml?v=$VER" <<'EOF'
import json, sys
path, entry = sys.argv[1], sys.argv[2]
data = json.load(open(path))
items = [x for x in data.get("ExtensionInstallForcelist", []) if not x.startswith(entry.split(";")[0])]
data["ExtensionInstallForcelist"] = items + [entry]
open(path, "w").write(json.dumps(data, indent=2) + "\n")
print("\n".join(data["ExtensionInstallForcelist"]))
EOF
rm -f "$POL/typhon-sharebyhand.json"
echo "backup: $BK"
echo "ALL DONE (restart Chrome)"
