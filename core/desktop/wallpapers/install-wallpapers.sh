#!/usr/bin/env bash
# Cài đặt bộ 10 hình nền 4K Typhon vào rootfs hoặc hệ thống (yêu cầu quyền root)
# và dọn sạch hình nền mặc định Ubuntu/Debian.
set -euo pipefail

ROOT="${1:-}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
BG_DIR="$ROOT/usr/share/backgrounds/typhon"
PROP_DIR="$ROOT/usr/share/gnome-background-properties"

mkdir -p "$BG_DIR" "$PROP_DIR"
python3 "$SCRIPT_DIR/generate_wallpapers.py" --out-dir "$BG_DIR"
install -Dm644 "$SCRIPT_DIR/typhon-macos-wallpapers.xml" "$PROP_DIR/typhon-wallpapers.xml"

# Gỡ hình nền Ubuntu/warty dư thừa trong rootfs/hệ thống
rm -f "$ROOT"/usr/share/backgrounds/*ubuntu* \
      "$ROOT"/usr/share/backgrounds/*warty* \
      "$ROOT"/usr/share/gnome-background-properties/*ubuntu*
