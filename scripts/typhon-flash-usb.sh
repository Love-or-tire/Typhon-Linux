#!/usr/bin/env bash
# Typhon Linux — Automated Manifest-Driven Download & Bootable USB Creator (Linux / macOS)
# SPDX-License-Identifier: MIT · Copyright (c) 2026 Love-or-tire
#
# Dynamically resolves the latest signed Minimal ISO from manifest.json:
#   1. Tries direct single-file download from Cloudflare R2 Free-Tier CDN first.
#   2. Automatically falls back to reassembling split parts from GitHub Releases if R2 is unreachable.
#   3. Verifies SHA-256 & GPG signature (when gpg is present) before touching any USB block device.
#
# Usage:
#   bash typhon-flash-usb.sh                    # Download, verify, auto-detect USB & flash
#   bash typhon-flash-usb.sh /dev/sdX           # Flash specific USB device
#   bash typhon-flash-usb.sh --verify-only      # Download/check manifest & exit without flashing

set -euo pipefail

REPO="Love-or-tire/Typhon-Linux"
MANIFEST_URL="${TYPHON_MANIFEST_URL:-https://raw.githubusercontent.com/$REPO/main/manifest.json}"
GPG_KEY_URL="${TYPHON_GPG_KEY_URL:-https://raw.githubusercontent.com/$REPO/main/typhon-release-key.gpg}"

VERIFY_ONLY=0
TARGET=""
for arg in "$@"; do
  case "$arg" in
    --verify-only) VERIFY_ONLY=1 ;;
    -h|--help) sed -n '2,14p' "$0"; exit 0 ;;
    *)
      if [ ! -b "$arg" ] && [ ! -c "$arg" ]; then
        echo "Not a block device: $arg" >&2
        exit 1
      fi
      TARGET="$arg"
      ;;
  esac
done

echo "============================================================"
echo "  Typhon Linux — Minimal Immutable ISO & USB Creator"
echo "============================================================"

MANIFEST_JSON="$(curl -fsSL "$MANIFEST_URL" 2>/dev/null || true)"
if [ -n "$MANIFEST_JSON" ] && command -v python3 >/dev/null 2>&1; then
  eval "$(printf '%s' "$MANIFEST_JSON" | python3 -c '
import json, shlex, sys
m = json.load(sys.stdin)
ver = m.get("latest_version", "1.0.0")
iso_obj = m.get("iso", {})
dl = m.get("downloads", {})
print("VERSION=" + shlex.quote(ver))
print("ISO_FILE=" + shlex.quote(iso_obj.get("file", f"typhon-{ver}-amd64.iso")))
print("EXPECTED_SHA256=" + shlex.quote(iso_obj.get("sha256", "")))
print("R2_MIRROR=" + shlex.quote(dl.get("single_file_mirror", "")))
print("PARTS=" + shlex.quote(" ".join(iso_obj.get("parts", []))))
')"
else
  VERSION="1.0.0"
  ISO_FILE="typhon-1.0.0-amd64.iso"
  EXPECTED_SHA256="c26d1536592274594a95882cdafe9656410e567fd25f1e85829493e8595e4677"
  R2_MIRROR="https://typhon-linux.typhon-linux-1.workers.dev/iso/typhon-1.0.0-amd64.iso"
  PARTS="typhon-1.0.0-amd64.iso.partaa typhon-1.0.0-amd64.iso.partab typhon-1.0.0-amd64.iso.partac"
fi

TAG="v$VERSION"
GH_BASE="https://github.com/$REPO/releases/download/$TAG"
WORK="${TMPDIR:-/tmp}/typhon-$VERSION-install"
ISO="$WORK/$ISO_FILE"
mkdir -p "$WORK"
cd "$WORK"

echo "Release channel : stable ($VERSION)"
echo "Target ISO      : $ISO_FILE"
echo "Expected SHA256 : $EXPECTED_SHA256"

if [ "$VERIFY_ONLY" -eq 1 ]; then
  echo "Manifest resolution verified successfully (--verify-only)."
  exit 0
fi

echo ""
echo "WARNING: Flashing a USB drive will ERASE ALL DATA on that USB."
echo ""

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    echo "No sha256sum/shasum found — install coreutils." >&2
    exit 1
  fi
}

NEED_DOWNLOAD=1
if [ -f "$ISO" ] && [ "$(sha256_file "$ISO")" = "$EXPECTED_SHA256" ]; then
  echo "[1/4] Existing verified ISO found at $ISO — skipping download."
  NEED_DOWNLOAD=0
fi

if [ "$NEED_DOWNLOAD" -eq 1 ]; then
  echo "[1/4] Downloading $ISO_FILE (trying Cloudflare R2 CDN first, fallback to GitHub Releases)..."
  DOWNLOADED_SINGLE=0
  if [ -n "$R2_MIRROR" ]; then
    if curl -fL --retry 3 --retry-delay 2 --progress-bar -o "$ISO.tmp" "$R2_MIRROR"; then
      mv "$ISO.tmp" "$ISO"
      DOWNLOADED_SINGLE=1
    else
      rm -f "$ISO.tmp"
      echo "  Cloudflare R2 direct mirror unavailable; falling back to GitHub Release parts..."
    fi
  fi

  if [ "$DOWNLOADED_SINGLE" -eq 0 ]; then
    # shellcheck disable=SC2086
    for part in $PARTS; do
      if [ ! -f "$part" ]; then
        curl -fL --retry 5 --retry-delay 3 --progress-bar -o "$part.tmp" "$GH_BASE/$part"
        mv "$part.tmp" "$part"
      fi
    done
    echo "[2/4] Reassembling $ISO_FILE..."
    # shellcheck disable=SC2086
    cat $PARTS > "$ISO"
  fi
fi

echo "[3/4] Verifying SHA-256 cryptographic checksum..."
GOT="$(sha256_file "$ISO")"
echo "  expected: $EXPECTED_SHA256"
echo "  actual  : $GOT"
if [ "$GOT" != "$EXPECTED_SHA256" ]; then
  echo "CHECKSUM MISMATCH — refusing to flash! Clean $WORK and retry." >&2
  exit 1
fi
echo "Checksum OK."

# Optional detached GPG verification if .asc signature exists on mirror/release
if command -v gpg >/dev/null 2>&1; then
  if curl -fsSL -o "$WORK/typhon-release-key.gpg" "$GPG_KEY_URL" 2>/dev/null && \
     curl -fsSL -o "$ISO.asc" "$GH_BASE/$ISO_FILE.asc" 2>/dev/null; then
    GNUPGHOME="$WORK/.gnupg"
    mkdir -p "$GNUPGHOME" && chmod 700 "$GNUPGHOME"
    gpg --homedir "$GNUPGHOME" --batch --import "$WORK/typhon-release-key.gpg" >/dev/null 2>&1 || true
    gpg --homedir "$GNUPGHOME" --batch --verify "$ISO.asc" "$ISO" && echo "GPG Signature Verified OK."
  fi
fi

if [ -z "$TARGET" ]; then
  if ! command -v lsblk >/dev/null 2>&1; then
    echo "Cannot auto-detect USB on macOS. Run 'diskutil list' and pass: bash typhon-flash-usb.sh /dev/rdiskN" >&2
    exit 1
  fi
  echo ""
  echo "[4/4] Waiting for an 8 GB+ USB drive — plug it in now..."
  usb_devices() {
    lsblk -dno NAME,TRAN,RM,SIZE 2>/dev/null | awk '$2 == "usb" || ($3 == "1" && $4 != "") { print $1 }'
  }
  while :; do
    CANDS=()
    while IFS= read -r line; do [ -n "$line" ] && CANDS+=("$line"); done < <(usb_devices)
    if [ "${#CANDS[@]}" -eq 1 ]; then
      TARGET="/dev/${CANDS[0]}"
      break
    elif [ "${#CANDS[@]}" -gt 1 ]; then
      echo "  Multiple USB drives detected — unplug all except the target drive..."
    fi
    sleep 2
  done
fi

echo ""
echo "USB target: $TARGET"
if command -v lsblk >/dev/null 2>&1; then lsblk -no NAME,SIZE,MODEL "$TARGET" 2>/dev/null || true; fi
echo "ALL DATA on $TARGET WILL BE ERASED. Press Ctrl+C within 10s to cancel."
for i in 10 9 8 7 6 5 4 3 2 1; do
  echo "  Flashing in $i s..."
  sleep 1
done

if [ "$(uname -s)" = "Darwin" ]; then
  diskutil unmountDisk "$TARGET" || true
  sudo dd if="$ISO" of="$TARGET" bs=4m status=progress
  sync
  diskutil eject "$TARGET" || true
else
  for part in $(lsblk -lnpo NAME "$TARGET" 2>/dev/null); do
    sudo umount "$part" 2>/dev/null || true
  done
  sudo dd if="$ISO" of="$TARGET" bs=4M conv=fsync status=progress
  sync
fi

echo ""
echo "DONE! USB is ready to boot Typhon Linux $VERSION."
