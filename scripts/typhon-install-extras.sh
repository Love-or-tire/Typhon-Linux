#!/bin/bash
# Typhon extras: big apps that cannot ship in the repo, fetched from their official releases when you install.
#   sudo bash typhon-install-extras.sh [ghidra] [jadx]        (no argument: all of them)
#   sudo bash typhon-install-extras.sh --undo
# Each download is checked against the SHA-256 that GitHub publishes for the release asset.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
say() { printf '\n\033[1;31m== %s\033[0m\n' "$*"; }
W=$(mktemp -d); trap 'rm -rf -- "$W"' EXIT

if [[ ${1:-} == --undo ]]; then
    rm -rf /opt/ghidra /opt/jadx
    rm -f /usr/local/bin/ghidra /usr/local/bin/jadx /usr/local/bin/jadx-gui \
          /usr/share/applications/ghidra.desktop /usr/share/applications/jadx-gui.desktop
    echo "removed (the JDK from apt stays)"; exit 0
fi
want=("$@"); (( ${#want[@]} )) || want=(ghidra jadx)

# release_asset REPO REGEX -> prints "url sha256" of the first asset of the latest release that matches
release_asset() {
    curl -fsSL "https://api.github.com/repos/$1/releases/latest" | python3 -c '
import json, re, sys
rel = json.load(sys.stdin)
for a in rel["assets"]:
    if re.fullmatch(sys.argv[1], a["name"]):
        print(a["browser_download_url"], (a.get("digest") or "").removeprefix("sha256:"), a["name"]); break
else:
    sys.exit("no asset matches " + sys.argv[1])' "$2"
}

fetch() {   # URL SHA256 FILE
    curl -fL --progress-bar -o "$3" "$1"
    if [[ -n $2 ]]; then echo "$2  $3" | sha256sum -c - >/dev/null || { echo "checksum mismatch for $3" >&2; exit 1; }
    else echo "warning: GitHub published no checksum for $(basename "$3")" >&2; fi
}

java_ready() { apt-get install -y openjdk-25-jdk >/dev/null 2>&1 || apt-get install -y default-jdk >/dev/null; }

for app in "${want[@]}"; do
    case $app in
    ghidra)
        say "Ghidra (NSA, official release)"
        read -r url sha name < <(release_asset NationalSecurityAgency/ghidra 'ghidra_.*_PUBLIC_.*\.zip')
        apt-get install -y unzip >/dev/null; java_ready
        fetch "$url" "$sha" "$W/$name"
        rm -rf /opt/ghidra "$W/g"; mkdir -p "$W/g"; unzip -q "$W/$name" -d "$W/g"
        mv "$W"/g/ghidra_* /opt/ghidra
        ln -sf /opt/ghidra/ghidraRun /usr/local/bin/ghidra
        cat > /usr/share/applications/ghidra.desktop <<'EOF'
[Desktop Entry]
Name=Ghidra
Comment=Software Reverse Engineering Suite
Exec=/usr/local/bin/ghidra
Icon=ghidra
Terminal=false
Type=Application
Categories=Development;
EOF
        ;;
    jadx)
        say "jadx (skylot, official release)"
        read -r url sha name < <(release_asset skylot/jadx 'jadx-[0-9.]+\.zip')
        apt-get install -y unzip >/dev/null; java_ready
        fetch "$url" "$sha" "$W/$name"
        rm -rf /opt/jadx; mkdir -p /opt/jadx; unzip -q "$W/$name" -d /opt/jadx
        ln -sf /opt/jadx/bin/jadx /usr/local/bin/jadx; ln -sf /opt/jadx/bin/jadx-gui /usr/local/bin/jadx-gui
        cat > /usr/share/applications/jadx-gui.desktop <<'EOF'
[Desktop Entry]
Name=jadx-gui
Comment=Dex to Java decompiler
Exec=/usr/local/bin/jadx-gui %F
Icon=jadx-gui
Terminal=false
Type=Application
Categories=Development;
EOF
        ;;
    *) echo "unknown extra: $app (ghidra, jadx)" >&2; exit 1 ;;
    esac
done
echo "ALL DONE"
