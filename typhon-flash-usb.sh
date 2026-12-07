#!/usr/bin/env bash
# Typhon Linux 1.0.0 — Automated Download & Bootable USB Creator (Linux / macOS)
set -euo pipefail

BASE="https://github.com/Love-or-tire/Typhon-linux-updates/releases/download/v1.0.0"
WORK="${TMPDIR:-/tmp}/typhon-1.0.0-install"
mkdir -p "$WORK"
cd "$WORK"

echo "============================================================"
echo "  Typhon Linux 1.0.0 — Auto Download & USB Creator"
echo "============================================================"
echo "WARNING: Flashing a USB drive will ERASE ALL DATA on that USB."
echo ""

echo "[1/4] Downloading Typhon Linux 1.0.0 ISO parts..."
for p in partaa partab partac; do
  if [ ! -f "typhon-1.0.0-amd64.iso.$p" ]; then
    curl -fL --progress-bar -o "typhon-1.0.0-amd64.iso.$p" "$BASE/typhon-1.0.0-amd64.iso.$p"
  fi
done
curl -fsSL -o SHA256SUMS "$BASE/SHA256SUMS"

echo "[2/4] Reassembling typhon-1.0.0-amd64.iso..."
cat typhon-1.0.0-amd64.iso.partaa typhon-1.0.0-amd64.iso.partab typhon-1.0.0-amd64.iso.partac > typhon-1.0.0-amd64.iso

echo "[3/4] Verifying SHA-256 checksum..."
if command -v sha256sum >/dev/null 2>&1; then
  sha256sum -c SHA256SUMS
elif command -v shasum >/dev/null 2>&1; then
  shasum -a 256 -c SHA256SUMS
fi

echo ""
echo "[4/4] Connected removable drives:"
if command -v lsblk >/dev/null 2>&1; then
  lsblk -d -o NAME,SIZE,TRAN,MODEL | grep -E "NAME|usb" || lsblk -d -o NAME,SIZE,TRAN,MODEL
else
  diskutil list external 2>/dev/null || true
fi
echo ""
read -rp "Enter target USB device (e.g. /dev/sda or /dev/disk2, or leave blank to skip flashing): " TARGET
if [ -z "$TARGET" ]; then
  echo "ISO saved at: $WORK/typhon-1.0.0-amd64.iso"
  exit 0
fi

read -rp "ALL DATA on $TARGET will be permanently erased! Type YES to continue: " CONFIRM
if [ "$CONFIRM" != "YES" ]; then
  echo "Canceled. ISO is saved at: $WORK/typhon-1.0.0-amd64.iso"
  exit 1
fi

echo "Flashing $TARGET..."
sudo dd if="$WORK/typhon-1.0.0-amd64.iso" of="$TARGET" bs=4M status=progress conv=fsync
sync
echo ""
echo "DONE! Your USB ($TARGET) is ready to boot Typhon Linux 1.0.0."
