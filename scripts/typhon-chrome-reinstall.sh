#!/bin/bash
# Makes a running Chrome drop and reinstall the policy-installed Share ByHand extension, so it comes up at the
# version in /usr/share/typhon/chrome (a profile that stays on an old version never updates by itself).
# Chrome watches its policy files, so no restart is needed: the entry goes away, Chrome uninstalls the extension,
# then the entry comes back and Chrome installs the current package. Keep Chrome open while this runs.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
HERE="$(dirname "$(readlink -f "$0")")"
POL=/etc/opt/chrome/policies/managed/typhon-adblock.json
ID=aechlimadfcpfgokpklknpcanlddkklb
[[ -f $POL ]] || { echo "no $POL" >&2; exit 1; }
cp -a "$POL" "/var/backups/typhon-adblock.json.$(date +%Y%m%d-%H%M%S)"

python3 - "$POL" "$ID" <<'EOF'
import json, sys
path, ext = sys.argv[1], sys.argv[2]
data = json.load(open(path))
data["ExtensionInstallForcelist"] = [x for x in data.get("ExtensionInstallForcelist", []) if not x.startswith(ext)]
open(path, "w").write(json.dumps(data, indent=2) + "\n")
print("removed", ext)
EOF
echo "waiting for Chrome to uninstall it..."
sleep 30
bash "$HERE/typhon-chrome-sharebyhand.sh"
echo "ALL DONE: the extension is back in Chrome in a few seconds (version 1.1.1)"
