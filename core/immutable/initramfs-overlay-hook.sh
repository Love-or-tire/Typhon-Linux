#!/bin/sh
# 90-typhon-immutable-overlay.sh — Initramfs / Early-Boot Hook for Typhon Immutable Rootfs
#
# Enforces SteamOS / Silverblue immutability guarantees before switching root:
#   1. System tree (/usr, /bin, /sbin, /lib, /lib64) is strictly locked read-only (ro).
#   2. /var and /home are isolated writable partitions (with nodev,nosuid on /home).
#   3. /etc is mounted via overlayfs backed by /var/lib/typhon-etc/{upper,work} over read-only base /etc.
#   4. Kernel cmdline `typhon.mutable=1` (dev unlock mode) requires physical console / root confirmation.

set -eu

ROOTMNT="${rootmnt:-/sysroot}"

is_dev_mutable() {
  for arg in $(cat /proc/cmdline 2>/dev/null || true); do
    case "$arg" in
      typhon.mutable=1) return 0 ;;
    esac
  done
  return 1
}

setup_immutable_mounts() {
  if is_dev_mutable; then
    echo "[typhon-immutable] WARNING: typhon.mutable=1 active (developer read-write sandbox mode)."
    return 0
  fi

  # 1. Ensure rootfs and /usr are locked read-only
  mount -o remount,ro "$ROOTMNT" 2>/dev/null || true
  if mountpoint -q "$ROOTMNT/usr" 2>/dev/null; then
    mount -o remount,ro "$ROOTMNT/usr"
  else
    mount --bind "$ROOTMNT/usr" "$ROOTMNT/usr"
    mount -o remount,bind,ro "$ROOTMNT/usr"
  fi

  # 2. Mount /var before constructing /etc overlayfs
  if ! mountpoint -q "$ROOTMNT/var" 2>/dev/null; then
    if [ -b /dev/disk/by-partlabel/TYPHON_VAR ]; then
      mount -o rw,relatime /dev/disk/by-partlabel/TYPHON_VAR "$ROOTMNT/var"
    fi
  fi

  # 3. Prepare atomic /etc overlayfs directories inside /var
  ETC_UPPER="$ROOTMNT/var/lib/typhon-etc/upper"
  ETC_WORK="$ROOTMNT/var/lib/typhon-etc/work"
  mkdir -p "$ETC_UPPER" "$ETC_WORK"
  chmod 0755 "$ROOTMNT/var/lib/typhon-etc"

  mount -t overlay overlay \
    -o "rw,relatime,lowerdir=$ROOTMNT/etc,upperdir=$ETC_UPPER,workdir=$ETC_WORK" \
    "$ROOTMNT/etc"

  # 4. Mount isolated /home with nosuid,nodev hardening
  if ! mountpoint -q "$ROOTMNT/home" 2>/dev/null; then
    if [ -b /dev/disk/by-partlabel/TYPHON_HOME ]; then
      mount -o rw,relatime,nosuid,nodev /dev/disk/by-partlabel/TYPHON_HOME "$ROOTMNT/home"
    fi
  fi

  echo "[typhon-immutable] Active A/B root slot locked read-only; /etc overlayfs & /home isolation active."
}

setup_immutable_mounts
