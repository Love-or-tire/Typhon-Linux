#!/usr/bin/env bash
# Typhon Linux 1.1.0 — Automated Download & Bootable USB Creator (Linux / macOS)
# SPDX-License-Identifier: MIT · Copyright (c) 2026 Love-or-tire
# Run a pre-downloaded copy:  bash typhon-flash-usb.sh
set -euo pipefail

REPO="Love-or-tire/Typhon-Linux"
TAG="v1.1.0"
BASE="https://github.com/$REPO/releases/download/$TAG"
EXPECTED_SHA256="cdd09f1812223f2924cbe077dd2b346c953e0fab7e93a555e1a42f608367b45a"
WORK="${TMPDIR:-/tmp}/typhon-1.1.0-install"
ISO="$WORK/typhon-1.1.0-amd64.iso"
mkdir -p "$WORK"
cd "$WORK"

echo "============================================================"
echo "  Typhon Linux 1.1.0 — Auto Download & USB Creator"
echo "============================================================"
echo "WARNING: Flashing a USB drive will ERASE ALL DATA on that USB."
echo ""

if [ -n "${1:-}" ] && [ -b "${1:-}" ]; then
  TARGET="$1"
  echo "[skip] Using the USB device given on the command line: $TARGET"
else
  echo "[1/4] Downloading Typhon Linux 1.1.0 ISO parts..."
  for p in partaa partab partac; do
    if [ ! -f "typhon-1.1.0-amd64.iso.$p" ]; then
      curl -fL --retry 5 --retry-delay 3 --progress-bar \
        -o "typhon-1.1.0-amd64.iso.$p" "$BASE/typhon-1.1.0-amd64.iso.$p"
    fi
  done

  echo "[2/4] Reassembling typhon-1.1.0-amd64.iso..."
  cat typhon-1.1.0-amd64.iso.partaa \
      typhon-1.1.0-amd64.iso.partab \
      typhon-1.1.0-amd64.iso.partac > "$ISO"

  echo "[3/4] Verifying SHA-256 checksum..."
  if command -v sha256sum >/dev/null 2>&1; then
    GOT=$(sha256sum "$ISO" | awk '{print $1}')
  elif command -v shasum >/dev/null 2>&1; then
    GOT=$(shasum -a 256 "$ISO" | awk '{print $1}')
  else
    echo "No sha256sum/shasum found — install coreutils and re-run." >&2
    exit 1
  fi
  echo "expected: $EXPECTED_SHA256"
  echo "actual  : $GOT"
  if [ "$GOT" != "$EXPECTED_SHA256" ]; then
    echo "CHECKSUM MISMATCH - refusing to flash. Delete the .iso.part* files and re-run." >&2
    exit 1
  fi
  echo "Checksum OK."

  echo ""
  echo "[4/4] Waiting for a USB drive — just plug it in (8 GB or bigger)."
  echo "      The flash starts automatically a few seconds after detection."
  echo "      Pass the device explicitly instead: bash typhon-flash-usb.sh /dev/sdX"

  usb_devices() {
    if command -v lsblk >/dev/null 2>&1; then
      lsblk -dno NAME,TRAN,RM,SIZE 2>/dev/null | awk '$2 == "usb" || ($3 == "1" && $4 != "") { print $1 }'
    fi
  }

  while :; do
    CANDS=()
    while IFS= read -r line; do [ -n "$line" ] && CANDS+=("$line"); done < <(usb_devices)
    if [ "${#CANDS[@]}" -eq 1 ]; then
      TARGET="/dev/${CANDS[0]}"
      break
    fi
    if [ "${#CANDS[@]}" -gt 1 ]; then
      echo "  More than one USB is plugged in — unplug all but the target one..."
    fi
    sleep 2
  done
fi

echo ""
echo "USB detected: $TARGET"
if command -v lsblk >/dev/null 2>&1; then lsblk -no NAME,SIZE,MODEL "$TARGET" 2>/dev/null || true; fi
echo "ALL DATA on $TARGET WILL BE ERASED. Press Ctrl+C to cancel."
for i in 10 9 8 7 6 5 4 3 2 1; do
  echo "  Starting in $i s ..."
  sleep 1
done

echo "Flashing $TARGET..."
sudo dd if="$ISO" of="$TARGET" bs=4M status=progress conv=fsync
sync
echo ""
echo "DONE! Your USB ($TARGET) is ready to boot Typhon Linux 1.1.0."
