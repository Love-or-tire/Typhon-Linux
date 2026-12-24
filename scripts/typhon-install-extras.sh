#!/bin/bash
# Typhon extras: big apps & Electron suites built from clean source, fetched when you install (zero personal data).
#   sudo bash typhon-install-extras.sh [tools] [ghidra] [jadx] [claude] [asar] [nuclei] [office] [webapps]
#   tools   = core/build/packages/typhon-tools.list      claude  = Claude Code CLI (official installer)
#   asar    = @electron/asar (npm)                       nuclei  = nuclei (go)
#   office  = Typhon Office (Electron: Word/Excel/PPT)
#   webapps = AdBlock Facebook & Otter.ai Chrome apps + Wayland/GPU Electron/Chrome flags
#   sudo bash typhon-install-extras.sh --undo
# Each download is checked against the SHA-256 that GitHub publishes for the release asset.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
say() { printf '\n\033[1;31m== %s\033[0m\n' "$*"; }
W=$(mktemp -d); trap 'rm -rf -- "$W"' EXIT

if [[ ${1:-} == --undo ]]; then
    rm -rf /opt/ghidra /opt/jadx /opt/typhon-office
    rm -f /usr/share/applications/typhon-word.desktop /usr/share/applications/typhon-excel.desktop \
          /usr/share/applications/typhon-powerpoint.desktop \
          /usr/share/applications/typhon-facebook.desktop /usr/share/applications/otter-ai.desktop \
          /usr/local/bin/nuclei
    rm -f /usr/local/bin/ghidra /usr/local/bin/jadx /usr/local/bin/jadx-gui \
          /usr/share/applications/ghidra.desktop /usr/share/applications/jadx-gui.desktop
    echo "removed (the JDK from apt and your ~/.config data stay untouched)"; exit 0
fi
want=("$@"); (( ${#want[@]} )) || want=(tools ghidra jadx claude asar nuclei office webapps)
REPO=Love-or-tire/Typhon-Linux
U=${SUDO_USER:-root}; UH=$(getent passwd "$U" | cut -d: -f6)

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
    tools)
        say "Command-line tools (apt)"
        curl -fsSL "https://raw.githubusercontent.com/$REPO/main/core/build/packages/typhon-tools.list" -o "$W/tools.list"
        mapfile -t pk < <(grep -v '^#' "$W/tools.list" | sed '/^$/d')
        apt-get install -y "${pk[@]}" || { echo "some packages failed one by one:"; for p in "${pk[@]}"; do apt-get install -y "$p" >/dev/null 2>&1 || echo "  skipped $p"; done; }
        ;;
    claude)
        say "Claude Code CLI (official installer, for $U)"
        runuser -u "$U" -- bash -c 'curl -fsSL https://claude.ai/install.sh | bash'
        ;;
    asar)
        say "@electron/asar (npm)"
        apt-get install -y nodejs npm >/dev/null
        npm install -g --prefix /usr/local @electron/asar
        ;;
    nuclei)
        say "nuclei (go install, for $U)"
        apt-get install -y golang-go >/dev/null
        runuser -u "$U" -- env HOME="$UH" go install github.com/projectdiscovery/nuclei/v3/cmd/nuclei@latest
        ln -sf "$UH/go/bin/nuclei" /usr/local/bin/nuclei
        ;;
    office)
        say "Typhon Office (Electron, from this repository)"
        apt-get install -y nodejs npm >/dev/null
        rm -rf /opt/typhon-office "$W/src"; mkdir -p "$W/src" /opt/typhon-office
        curl -fsSL "https://github.com/$REPO/archive/refs/heads/main.tar.gz" | tar -xz -C "$W/src" --strip-components=1 "Typhon-Linux-main/apps/typhon-office"
        cp -a "$W/src/apps/typhon-office/." /opt/typhon-office/
        (cd /opt/typhon-office && for t in 1 2 3; do npm ci --omit=dev --no-audit --no-fund --fetch-timeout=120000 --fetch-retries=5 && break || { echo "npm failed, retry $t"; sleep 5; }; done; test -x node_modules/.bin/electron)
        for a in word:Word excel:Excel powerpoint:PowerPoint; do
            id=${a%%:*}; nm=${a##*:}
            cat > "/usr/share/applications/typhon-$id.desktop" <<EOF
[Desktop Entry]
Name=$nm
Comment=Typhon Office
Exec=env CHROME_DESKTOP=typhon-$id.desktop /opt/typhon-office/node_modules/.bin/electron --no-sandbox --class=typhon-$id --name=typhon-$id /opt/typhon-office/main.js --app=$id %U
Icon=/opt/typhon-office/icons/$id.svg
Terminal=false
Type=Application
Categories=Office;
$(grep '^MimeType=' "/opt/typhon-office/desktop/typhon-$id.desktop")
StartupWMClass=typhon-$id
EOF
        done
        ;;
    webapps)
        say "Web apps (Facebook AdBlock, Otter.ai) and Electron/Chrome GPU Wayland flags"
        install -d /etc/skel/.config
        cat > /etc/skel/.config/chrome-flags.conf <<'EOF'
--enable-gpu-rasterization
--enable-zero-copy
--ignore-gpu-blocklist
--enable-features=VaapiVideoDecoder,VaapiIgnoreDriverChecks,ParallelDownloading,BackForwardCache
--disable-features=InterestFeedContentSuggestions
--renderer-process-limit=12
--disk-cache-size=1073741824
EOF
        cat > /etc/skel/.config/electron-flags.conf <<'EOF'
--ozone-platform-hint=auto
--enable-gpu-rasterization
--enable-zero-copy
EOF
        if [[ -n $UH && -d $UH && $U != root ]]; then
            install -d -o "$U" -g "$U" "$UH/.config"
            for cf in chrome-flags.conf electron-flags.conf; do
                [[ -f "$UH/.config/$cf" ]] || install -m 644 -o "$U" -g "$U" "/etc/skel/.config/$cf" "$UH/.config/$cf"
            done
        fi
        cat > /usr/share/applications/typhon-facebook.desktop <<'EOF'
[Desktop Entry]
Version=1.0
Type=Application
Name=Facebook
Comment=Facebook chạy độc lập tích hợp chặn quảng cáo
Exec=google-chrome-stable --app=https://www.facebook.com --class=TyphonFacebook
Icon=facebook
Terminal=false
Categories=Network;
StartupWMClass=TyphonFacebook
EOF
        cat > /usr/share/applications/otter-ai.desktop <<'EOF'
[Desktop Entry]
Name=Otter.ai
Comment=AI Voice Transcription & Meeting Notes
Exec=google-chrome-stable --app=https://otter.ai
Terminal=false
Type=Application
Icon=audio-input-microphone
Categories=AudioVideo;Audio;Office;
StartupWMClass=otter.ai
EOF
        ;;
    *) echo "unknown extra: $app" >&2; exit 1 ;;
    esac
done
echo "ALL DONE"
