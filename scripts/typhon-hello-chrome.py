#!/usr/bin/env python3
"""Adds the Typhon Hello extension to Chrome's policy (or takes it out with --undo). Run by typhon-hello-install.sh.

It uses ExtensionSettings: ExtensionInstallForcelist is owned by the ad blocker's policy file, and Chrome reads
each policy from one file only. For the same reason an existing ExtensionSettings is extended where it is.
"""
import json
import re
import sys
from pathlib import Path

MANAGED = Path("/etc/opt/chrome/policies/managed")
UPDATES = Path("/usr/share/typhon/chrome/typhon-hello.xml")
OWN = MANAGED / "typhon-hello.json"
undo = "--undo" in sys.argv

holder = OWN
for path in sorted(MANAGED.glob("*.json")):
    try:
        if "ExtensionSettings" in json.loads(path.read_text()):
            holder = path
    except ValueError as e:
        print(f"{path}: {e}; skipped", file=sys.stderr)
policy = json.loads(holder.read_text()) if holder.exists() else {}
settings = policy.setdefault("ExtensionSettings", {})

for old in [k for k, v in settings.items() if "typhon-hello.xml" in v.get("update_url", "")]:
    del settings[old]
if not undo:
    xml = UPDATES.read_text()
    app_id = re.search(r"appid='([a-p]{32})'", xml)[1]
    version = re.search(r"<updatecheck [^>]*version='([^']+)'", xml)[1]
    # Without the override Chrome looks for updates in its own store. The minimum version makes it update an older
    # copy at once: in half a minute while it runs, or at its next start.
    settings[app_id] = {"installation_mode": "force_installed", "update_url": f"file://{UPDATES}?v={version}",
                        "override_update_url": True, "minimum_version_required": version}

if not settings and holder == OWN:
    OWN.unlink(missing_ok=True)
else:
    holder.write_text(json.dumps(policy, indent=2) + "\n")
    holder.chmod(0o644)
print("Chrome extension:", "removed" if undo else f"Typhon Hello {version} in {holder}")
