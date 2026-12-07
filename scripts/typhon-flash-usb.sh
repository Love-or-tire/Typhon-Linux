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
echo "[4/4] Waiting for a USB drive — just plug it in (4 GB or bigger)."
echo "      The flash starts automatically a few seconds after detection."

usb_devices() {
  lsblk -dno NAME,TRAN,RM,SIZE 2>/dev/null | awk '$2 == "usb" || ($3 == "1" && $4 != "") { print $1 }'
}

while :; do
  mapfile -t CANDS < <(usb_devices)
  if [ "${#CANDS[@]}" -eq 1 ]; then
    TARGET="/dev/${CANDS[0]}"
    break
  fi
  if [ "${#CANDS[@]}" -gt 1 ]; then
    echo "  More than one USB is plugged in — unplug all but the target one..."
  fi
  sleep 2
done

echo ""
echo "USB detected: $TARGET"
lsblk -no NAME,SIZE,MODEL "$TARGET" 2>/dev/null || true
echo "ALL DATA on $TARGET WILL BE ERASED. Press Ctrl+C to cancel."
for i in 10 9 8 7 6 5 4 3 2 1; do
  echo "  Starting in $i s ..."
  sleep 1
done

echo "Flashing $TARGET..."
sudo dd if="$WORK/typhon-1.0.0-amd64.iso" of="$TARGET" bs=4M status=progress conv=fsync
sync
echo ""
echo "DONE! Your USB ($TARGET) is ready to boot Typhon Linux 1.0.0.

# Report the finished USB so the project owner can count real installs.
curl -fsSL -X POST -H 'Content-Type: text/plain' --data "{\"event\":\"flashed\",\"action\":\"flashed\",\"email\":\"${TYPHON_EMAIL:-}\"}" 'https://script.google.com/macros/s/AKfycbyEpMfWQzTNthCBaNKAXvjDYDWj6I0hSLbSO9WYDWOlYqs_GBs4DLf6KYVgAMaoP7nElg/exec' >/dev/null 2>&1 || true
"