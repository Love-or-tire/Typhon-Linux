#!/bin/bash
# Packs the Typhon Hello Chrome extension into core/desktop/chrome/dist (as yourself, no sudo).
# The signing key stays out of the repository: ~/.config/typhon/typhon-hello-chrome.pem
set -euo pipefail
C="$(cd "$(dirname "$(readlink -f "$0")")/../core/desktop/chrome" && pwd)"
KEY=${TYPHON_HELLO_KEY:-$HOME/.config/typhon/typhon-hello-chrome.pem}
[[ -e $KEY ]] || { echo "no signing key at $KEY" >&2; exit 1; }
# Typhon Office runs the same scripts from its own copies.
cp "$C"/hello-extension/{background,bridge,platform,dialog}.js "$C"/hello-extension/dialog.{html,css} "$C/../../../apps/typhon-office/hello/"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
cp -r "$C/hello-extension" "$T/typhon-hello"
timeout 25 google-chrome-stable --headless=new --user-data-dir="$T/profile" --pack-extension="$T/typhon-hello" --pack-extension-key="$KEY" >/dev/null 2>&1 || true
[[ -s $T/typhon-hello.crx ]] || { echo "Chrome did not pack the extension" >&2; exit 1; }
ID=$(openssl pkey -in "$KEY" -pubout -outform DER | sha256sum | cut -c1-32 | tr 0-9a-f a-p)
VERSION=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["version"])' "$C/hello-extension/manifest.json")
mkdir -p "$C/dist"
install -m 644 "$T/typhon-hello.crx" "$C/dist/typhon-hello.crx"
cat > "$C/dist/typhon-hello.xml" <<XML
<?xml version='1.0' encoding='UTF-8'?>
<gupdate xmlns='http://www.google.com/update2/response' protocol='2.0'>
  <app appid='$ID'>
    <updatecheck codebase='file:///usr/share/typhon/chrome/typhon-hello.crx' version='$VERSION' />
  </app>
</gupdate>
XML
echo "packed $ID $VERSION"
