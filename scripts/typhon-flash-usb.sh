#!/usr/bin/env bash
# Typhon Linux 1.0.0 — Automated Download & Bootable USB Creator (Linux / macOS)
# SPDX-License-Identifier: MIT · Copyright (c) 2026 Love-or-tire
# Run a pre-downloaded copy:  bash typhon-flash-usb.sh
set -euo pipefail

REPO="Love-or-tire/Typhon-Linux"
TAG="v1.0.0"
BASE="https://github.com/$REPO/releases/download/$TAG"
EXPECTED_SHA256="c26d1536592274594a95882cdafe9656410e567fd25f1e85829493e8595e4677"
WORK="${TMPDIR:-/tmp}/typhon-1.0.0-install"
ISO="$WORK/typhon-1.0.0-amd64.iso"
mkdir -p "$WORK"
cd "$WORK"

echo "============================================================"
echo "  Typhon Linux 1.0.0 — Auto Download & USB Creator"
echo "============================================================"
echo "WARNING: Flashing a USB drive will ERASE ALL DATA on that USB."
echo ""

TARGET=""
if [ -n "${1:-}" ]; then
  if [ ! -b "$1" ] && [ ! -c "$1" ]; then
    echo "Not a block device: $1" >&2
    exit 1
  fi
  TARGET="$1"
fi

# The ISO is always downloaded and verified, even when the USB device is given:
# flashing an unchecked (or missing) image must never happen.
echo "[1/4] Downloading Typhon Linux 1.0.0 ISO parts..."
for p in partaa partab partac; do
  if [ ! -f "typhon-1.0.0-amd64.iso.$p" ]; then
    # Download to .tmp first so an interrupted transfer is never mistaken for a finished part.
    curl -fL --retry 5 --retry-delay 3 --progress-bar \
      -o "typhon-1.0.0-amd64.iso.$p.tmp" "$BASE/typhon-1.0.0-amd64.iso.$p"
    mv "typhon-1.0.0-amd64.iso.$p.tmp" "typhon-1.0.0-amd64.iso.$p"
  fi
done

echo "[2/4] Reassembling typhon-1.0.0-amd64.iso..."
cat typhon-1.0.0-amd64.iso.partaa \
    typhon-1.0.0-amd64.iso.partab \
    typhon-1.0.0-amd64.iso.partac > "$ISO"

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
  echo "CHECKSUM MISMATCH - refusing to flash. Delete the .iso.part* files in $WORK and re-run." >&2
  exit 1
fi
echo "Checksum OK."

if [ -z "$TARGET" ]; then
  if ! command -v lsblk >/dev/null 2>&1; then
    # macOS has no lsblk: auto-detection would wait forever, so ask for the device.
    echo "" >&2
    echo "Cannot detect USB drives automatically on this system." >&2
    echo "Find the drive with 'diskutil list', then re-run: bash typhon-flash-usb.sh /dev/rdiskN" >&2
    exit 1
  fi

  echo ""
  echo "[4/4] Waiting for a USB drive — just plug it in (8 GB or bigger)."
  echo "      The flash starts automatically a few seconds after detection."
  echo "      Pass the device explicitly instead: bash typhon-flash-usb.sh /dev/sdX"

  usb_devices() {
    lsblk -dno NAME,TRAN,RM,SIZE 2>/dev/null | awk '$2 == "usb" || ($3 == "1" && $4 != "") { print $1 }'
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
echo "USB target: $TARGET"
if command -v lsblk >/dev/null 2>&1; then lsblk -no NAME,SIZE,MODEL "$TARGET" 2>/dev/null || true; fi
echo "ALL DATA on $TARGET WILL BE ERASED. Press Ctrl+C to cancel."
for i in 10 9 8 7 6 5 4 3 2 1; do
  echo "  Starting in $i s ..."
  sleep 1
done

# Mounted partitions would be written underneath a live filesystem: unmount them first.
if [ "$(uname -s)" = "Darwin" ]; then
  diskutil unmountDisk "$TARGET" || true
else
  for part in $(lsblk -lnpo NAME "$TARGET" 2>/dev/null); do
    sudo umount "$part" 2>/dev/null || true
  done
fi

echo "Flashing $TARGET..."
# 4194304 instead of 4M: BSD dd on macOS only accepts a lower-case "4m".
if [ "$(uname -s)" = "Darwin" ]; then
  sudo dd if="$ISO" of="$TARGET" bs=4194304
else
  sudo dd if="$ISO" of="$TARGET" bs=4194304 status=progress conv=fsync
fi
sync
echo ""
echo "DONE! Your USB ($TARGET) is ready to boot Typhon Linux 1.0.0."
