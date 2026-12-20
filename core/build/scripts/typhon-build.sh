#!/usr/bin/env bash
# typhon-build: builds the Typhon live ISO from a package list (RUST-PLAN B1, M2), not from the
# builder's running system. Runs as root on Debian or a system derived from it:
#   debootstrap Debian at the snapshot pinned in core/build/build.lock -> apt packages from
#   core/build/packages/typhon-$TYPHON_VERSION.list -> typhon-desktop .deb -> Typhon identity,
#   apps, icons, live hygiene (lib-typhon-rootfs.sh, shared with build-typhon-iso.sh) ->
#   squashfs (zstd) -> GRUB menu -> grub-mkrescue ISO (BIOS + UEFI) + SHA256SUMS + manifest.
#
# Environment:
#   TYPHON_DESKTOP_DEB  path to typhon-desktop_*.deb (required)
#   TYPHON_VERSION      default 1.0.1
#   TYPHON_SUITE        Debian codename, default: suite in core/build/build.lock
#   TYPHON_MIRROR       default: the snapshot.debian.org URL of the snapshot in build.lock. Any
#                       other mirror, such as https://deb.debian.org/debian, gives a build that
#                       cannot be repeated
#   TYPHON_PKG_LIST     default core/build/packages/typhon-$TYPHON_VERSION.list
#   TYPHON_CHROME       1 (default) adds Google's apt repository and installs google-chrome-stable
#   TYPHON_WORK_DIR     default /var/tmp/typhon-build (needs ~15 GB)
#   TYPHON_OUT_DIR      default core/build/release
#   TYPHON_MANIFEST_ONLY  1 stops after writing the manifest, to compare two builds with
#                       `typhon-build manifest diff` (default 0)
# The ISO is not GPG-signed here; release signing stays on the project machine.
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
  echo "Chạy với quyền root: sudo $0" >&2
  exit 1
fi

BUILD_SRC="$(cd "$(dirname "$0")/.." && pwd)"
TYPHON_VERSION="${TYPHON_VERSION:-1.0.1}"
TYPHON_DESKTOP_DEB="${TYPHON_DESKTOP_DEB:?đặt TYPHON_DESKTOP_DEB=<đường dẫn typhon-desktop_*.deb>}"
TYPHON_DESKTOP_DEB="$(readlink -f "$TYPHON_DESKTOP_DEB")"
LOCK_FILE="$BUILD_SRC/build.lock"
lock_value() { sed -n "s/^$1 = \"\([A-Za-z0-9]*\)\"\$/\1/p" "$LOCK_FILE"; }
SUITE="${TYPHON_SUITE:-$(lock_value suite)}"
SNAPSHOT="$(lock_value snapshot)"
if [ -z "$SUITE" ] || [ -z "$SNAPSHOT" ]; then
  echo "LỖI: thiếu suite hoặc snapshot trong $LOCK_FILE" >&2
  exit 1
fi
if [ -n "${TYPHON_MIRROR:-}" ]; then
  MIRROR="$TYPHON_MIRROR"
  SECURITY_MIRROR=https://security.debian.org/debian-security
else
  MIRROR="https://snapshot.debian.org/archive/debian/$SNAPSHOT"
  SECURITY_MIRROR="https://snapshot.debian.org/archive/debian-security/$SNAPSHOT"
fi
PKG_LIST="${TYPHON_PKG_LIST:-$BUILD_SRC/packages/typhon-$TYPHON_VERSION.list}"
WORK_DIR="${TYPHON_WORK_DIR:-/var/tmp/typhon-build}"
ROOTFS="$WORK_DIR/rootfs"
ISO_DIR="$WORK_DIR/iso"
OUT_DIR="${TYPHON_OUT_DIR:-$BUILD_SRC/release}"
ISO_NAME="typhon-$TYPHON_VERSION-amd64.iso"
VOLID="TYPHON_${TYPHON_VERSION//./_}"
export DEBIAN_FRONTEND=noninteractive LC_ALL=C.UTF-8

# shellcheck source=lib-typhon-rootfs.sh
. "$BUILD_SRC/scripts/lib-typhon-rootfs.sh"

[ -f "$PKG_LIST" ] || { echo "LỖI: không thấy danh sách gói $PKG_LIST" >&2; exit 1; }
[ -f "$TYPHON_DESKTOP_DEB" ] || { echo "LỖI: không thấy $TYPHON_DESKTOP_DEB" >&2; exit 1; }

log() { echo "[typhon-build] $*"; }
in_chroot() { chroot "$ROOTFS" env DEBIAN_FRONTEND=noninteractive LC_ALL=C.UTF-8 "$@"; }
KEYRING=/usr/share/keyrings/debian-archive-keyring.gpg
COMPONENTS="main contrib non-free non-free-firmware"
# write_debian_sources <mirror> <security mirror>
write_debian_sources() {
  cat > "$ROOTFS/etc/apt/sources.list.d/debian.sources" <<EOF
Types: deb
URIs: $1
Suites: $SUITE $SUITE-updates
Components: $COMPONENTS
Signed-By: $KEYRING

Types: deb
URIs: $2
Suites: $SUITE-security
Components: $COMPONENTS
Signed-By: $KEYRING
EOF
}

# Images outside git: a changed file stops the build now, not after an hour. Missing files only
# give a warning in step 6, because the release that holds them is not published yet.
if [ -d "$BUILD_SRC/assets" ] || [ -d "$BUILD_SRC/plymouth" ]; then
  (cd "$BUILD_SRC" && sha256sum --check --quiet --strict --ignore-missing assets.sha256) || {
    echo "LỖI: assets/ hoặc plymouth/ khác core/build/assets.sha256. Nếu cố ý đổi ảnh, chạy: typhon-build assets lock" >&2
    exit 1
  }
fi

log "=== [1/9] Công cụ trên máy dựng ==="
apt-get update -qq
apt-get install -y --no-install-recommends debootstrap squashfs-tools xorriso mtools \
  grub-efi-amd64-bin grub-pc-bin grub-common python3 curl ca-certificates gtk-update-icon-cache \
  debian-archive-keyring

log "=== [2/9] Kiểm tra kho Debian ==="
curl -fsSIL --retry 3 "$MIRROR/dists/$SUITE/InRelease" >/dev/null || {
  echo "LỖI: không đọc được $SUITE ở $MIRROR" >&2
  exit 1
}
log "Dùng $SUITE từ $MIRROR"
# debootstrap from an older host may not know a newer codename; every Debian release uses the
# same script as sid.
if [ ! -e "/usr/share/debootstrap/scripts/$SUITE" ]; then
  ln -s sid "/usr/share/debootstrap/scripts/$SUITE"
  log "debootstrap chưa biết $SUITE, dùng script sid"
fi

log "=== [3/9] debootstrap $SUITE vào $ROOTFS ==="
if mountpoint -q "$ROOTFS/proc" 2>/dev/null; then cleanup_mounts; fi
rm -rf "$WORK_DIR"
mkdir -p "$ROOTFS" "$ISO_DIR/live" "$ISO_DIR/boot/grub" "$OUT_DIR"
debootstrap --arch=amd64 --components="${COMPONENTS// /,}" --keyring="$KEYRING" "$SUITE" "$ROOTFS" "$MIRROR"

rm -f "$ROOTFS/etc/apt/sources.list"
write_debian_sources "$MIRROR" "$SECURITY_MIRROR"
# The Release files of testing expire after a week, and a snapshot is older than that. The
# signatures are still checked. snapshot.debian.org drops connections under load, hence the retries.
printf 'Acquire::Check-Valid-Until "false";\nAcquire::Retries "8";\n' > "$ROOTFS/etc/apt/apt.conf.d/99typhon-build"
# No services start inside the chroot; DNS comes from the builder until the end.
printf '#!/bin/sh\nexit 101\n' > "$ROOTFS/usr/sbin/policy-rc.d"
chmod 755 "$ROOTFS/usr/sbin/policy-rc.d"
RESOLV_LINK="$(readlink "$ROOTFS/etc/resolv.conf" || true)"
rm -f "$ROOTFS/etc/resolv.conf"
cp -L /etc/resolv.conf "$ROOTFS/etc/resolv.conf"
echo "typhon" > "$ROOTFS/etc/hostname"
printf '127.0.0.1 localhost\n127.0.1.1 typhon\n::1 localhost ip6-localhost ip6-loopback\n' > "$ROOTFS/etc/hosts"

typhon_chroot_mount
trap cleanup_mounts EXIT

log "=== [4/9] Cài gói từ $(basename "$PKG_LIST") ==="
in_chroot apt-get update
in_chroot apt-get install -y --no-install-recommends locales apt-utils
sed -i 's/^# *\(en_US.UTF-8\)/\1/; s/^# *\(vi_VN.UTF-8\)/\1/' "$ROOTFS/etc/locale.gen" 2>/dev/null || true
in_chroot locale-gen en_US.UTF-8 vi_VN.UTF-8 || true
printf 'LANG=en_US.UTF-8\n' > "$ROOTFS/etc/default/locale"

WANT=()
MISSING=()
while read -r p; do
  [ -n "$p" ] || continue
  # A package or a virtual package the archive provides.
  if in_chroot apt-cache show "$p" >/dev/null 2>&1 || \
     [ -n "$(in_chroot apt-cache showpkg "$p" 2>/dev/null | sed -n '/^Reverse Provides:/,$p' | sed 1d)" ]; then
    WANT+=("$p")
  else
    MISSING+=("$p")
  fi
done < <(sed 's/#.*//; s/[[:space:]]//g' "$PKG_LIST")
if [ "${#MISSING[@]}" -gt 0 ]; then
  echo "LỖI: $MIRROR ($SUITE) không có: ${MISSING[*]}. Sửa $PKG_LIST" >&2
  exit 1
fi
log "Cài ${#WANT[@]} gói"
in_chroot apt-get install -y --no-install-recommends "${WANT[@]}"

if [ "${TYPHON_CHROME:-1}" = 1 ]; then
  # 1.0.0 shipped Chrome from Google's repository; the dock and the Facebook web app use it.
  if curl -fsSL --retry 3 https://dl.google.com/linux/linux_signing_key.pub \
       -o "$ROOTFS/usr/share/keyrings/google-chrome.asc"; then
    printf 'Types: deb\nURIs: https://dl.google.com/linux/chrome/deb/\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /usr/share/keyrings/google-chrome.asc\n' \
      > "$ROOTFS/etc/apt/sources.list.d/google-chrome.sources"
    if in_chroot apt-get update && in_chroot apt-get install -y --no-install-recommends google-chrome-stable; then
      # Chrome's postinst adds its own .list for the same repository; keep one source.
      rm -f "$ROOTFS/etc/apt/sources.list.d/google-chrome.list"
    else
      log "CẢNH BÁO: không cài được google-chrome-stable"
      rm -f "$ROOTFS/etc/apt/sources.list.d/google-chrome.sources"
    fi
  else
    log "CẢNH BÁO: không tải được khoá kho Google; bỏ Chrome"
  fi
fi

log "=== [5/9] Gói typhon-desktop ==="
typhon_ext_vars
typhon_install_desktop_deb "$TYPHON_DESKTOP_DEB"

log "=== [6/9] Nhận diện Typhon, app, icon ==="
typhon_rootfs_identity
# Images (logo, wallpaper, Plymouth theme, Center icons) are not in git (core/build/.gitignore).
if [ -d "$BUILD_SRC/assets" ]; then
  for f in typhon-logo.png typhon-logo-512.png typhon-wallpaper.png typhon-center-icon.png; do
    [ -f "$BUILD_SRC/assets/$f" ] || log "CẢNH BÁO: thiếu assets/$f"
  done
  [ -f "$BUILD_SRC/assets/typhon-logo.png" ] && install -Dm644 "$BUILD_SRC/assets/typhon-logo.png" "$ROOTFS/usr/share/pixmaps/typhon-logo.png"
  [ -f "$BUILD_SRC/assets/typhon-logo-512.png" ] && install -Dm644 "$BUILD_SRC/assets/typhon-logo-512.png" "$ROOTFS/usr/share/icons/hicolor/512x512/apps/typhon-logo.png"
  [ -f "$BUILD_SRC/assets/typhon-wallpaper.png" ] && install -Dm644 "$BUILD_SRC/assets/typhon-wallpaper.png" "$ROOTFS/usr/share/backgrounds/typhon/typhon-wallpaper.png"
  [ -f "$BUILD_SRC/assets/typhon-center-icon.png" ] && install -Dm644 "$BUILD_SRC/assets/typhon-center-icon.png" "$ROOTFS/usr/share/typhon/center/typhon-center-icon.png"
else
  log "CẢNH BÁO: không có core/build/assets (logo, hình nền): GNOME dùng hình nền mặc định"
fi
typhon_vendor_art
if [ -f "$BUILD_SRC/plymouth/typhon-boot/typhon-boot.plymouth" ]; then
  mkdir -p "$ROOTFS/usr/share/plymouth/themes/typhon-boot"
  cp -a "$BUILD_SRC/plymouth/typhon-boot/." "$ROOTFS/usr/share/plymouth/themes/typhon-boot/"
  install -Dm644 "$BUILD_SRC/configs/plymouthd.conf" "$ROOTFS/etc/plymouth/plymouthd.conf"
else
  log "CẢNH BÁO: không có theme Plymouth typhon-boot (ảnh không nằm trong git): dùng theme có sẵn"
fi
install -Dm644 "$BUILD_SRC/configs/99-typhon-emoji.dconf" "$ROOTFS/etc/dconf/db/local.d/99-typhon-emoji"
install -Dm644 "$BUILD_SRC/configs/99-typhon-adblock.conf" "$ROOTFS/etc/systemd/resolved.conf.d/99-typhon-adblock.conf"
install -Dm644 "$BUILD_SRC/configs/95-typhon-adblock.json" "$ROOTFS/etc/opt/chrome/policies/managed/95-typhon-adblock.json"
install -Dm644 "$BUILD_SRC/configs/chrome-policies/typhon.json" "$ROOTFS/etc/opt/chrome/policies/managed/typhon.json"

# Typhon Center and TyHelp (Python front ends); the Rust helpers come from typhon-desktop in
# /usr/libexec/typhon, and the front ends still look in /usr/local/bin.
mkdir -p "$ROOTFS/usr/share/typhon/center/icons" "$ROOTFS/usr/local/bin"
cp "$BUILD_SRC/app-center/typhon_center.py" "$BUILD_SRC/app-center/rust_bridge.py" \
   "$BUILD_SRC/app-center/flathub_client.py" "$ROOTFS/usr/share/typhon/center/"
[ -d "$BUILD_SRC/app-center/icons" ] && cp -a "$BUILD_SRC/app-center/icons/." "$ROOTFS/usr/share/typhon/center/icons/"
for b in typhon-pkg-engine tyhelp-core typhon-airdrop-byhand; do
  [ -x "$ROOTFS/usr/libexec/typhon/$b" ] && ln -sf "/usr/libexec/typhon/$b" "$ROOTFS/usr/local/bin/$b"
done
# One-click repair (GRUB entry + typhon-help CLI); the Help app (yelp, patched) shows it and runs it.
install -Dm755 "$BUILD_SRC/../system/repair/typhon-help" "$ROOTFS/usr/local/bin/typhon-help"
ln -sf /usr/local/bin/typhon-help "$ROOTFS/usr/local/bin/typhon-repair"
install -Dm755 "$BUILD_SRC/../system/repair/typhon-boot-repair" "$ROOTFS/usr/libexec/typhon/boot-repair"
install -Dm755 "$BUILD_SRC/../system/repair/42_typhon" "$ROOTFS/etc/grub.d/42_typhon"
install -Dm644 "$BUILD_SRC/../system/repair/typhon-boot-repair.target" "$ROOTFS/etc/systemd/system/typhon-boot-repair.target"
install -Dm644 "$BUILD_SRC/../system/repair/typhon-boot-repair.service" "$ROOTFS/etc/systemd/system/typhon-boot-repair.service"
install -Dm644 "$BUILD_SRC/../system/repair/io.typhon.help.boot-repair.policy" \
  "$ROOTFS/usr/share/polkit-1/actions/io.typhon.help.boot-repair.policy"
install -Dm755 "$BUILD_SRC/tyhelp/telemetry-toggle" "$ROOTFS/usr/libexec/typhon/telemetry-toggle"
install -Dm644 "$BUILD_SRC/tyhelp/org.typhon.telemetry-toggle.policy" \
  "$ROOTFS/usr/share/polkit-1/actions/org.typhon.telemetry-toggle.policy"
install -Dm755 "$BUILD_SRC/settings/typhon_island_settings.py" \
  "$ROOTFS/usr/share/typhon/airdrop-byhand/typhon_island_settings.py"
CAM_SRC="$BUILD_SRC/../share/typhon/airdrop-byhand/airdrop-cam.py"
[ -f "$CAM_SRC" ] && install -Dm644 "$CAM_SRC" "$ROOTFS/usr/share/typhon/airdrop-byhand/airdrop-cam.py"
typhon_desktop_entries

typhon_rootfs_desktop_cleanup
typhon_check_image warn
typhon_whitesur_icons

log "=== [7/9] Phiên live (live-boot, live-config) ==="
# live-config creates this user at live boot, gives it sudo and logs it in through GDM. It does
# nothing without boot=live, so an installed system never logs in on its own.
mkdir -p "$ROOTFS/etc/live/config.conf.d"
cat > "$ROOTFS/etc/live/config.conf.d/typhon.conf" <<'EOF'
LIVE_HOSTNAME="typhon"
LIVE_USERNAME="typhon"
LIVE_USER_FULLNAME="Typhon Live"
EOF
# Live boot report on the first serial port, read by typhon-vmtest (core/rust/tools): one line per
# milestone, the failed system and user units, and when the desktop came up. Live session only, and
# only when the port exists. Change the lines here and in typhon-vmtest's report.rs together.
cat > "$ROOTFS/usr/libexec/typhon/typhon-live-report" <<'EOF'
#!/bin/sh
# typhon-live-report <stage>: the state of the live boot at multi-user or graphical.target, on ttyS0.
[ -c /dev/ttyS0 ] || exit 0
stage="${1:-graphical}"
user_systemctl() {
  runuser -u typhon -- env XDG_RUNTIME_DIR="/run/user/$(id -u typhon)" systemctl --user "$@" 2>/dev/null
}
desktop=inactive
if [ "$stage" = graphical ]; then
  i=0
  while [ $i -lt 60 ] && ! systemctl -q is-active gdm.service; do i=$((i + 1)); sleep 2; done
  i=0
  while [ $i -lt 180 ]; do
    if user_systemctl -q is-active gnome-session-initialized.target; then
      desktop="active uptime=$(cut -d. -f1 /proc/uptime)"
      # Units that start with the desktop need time to fail.
      sleep 20
      break
    fi
    i=$((i + 1)); sleep 1
  done
fi
{
  echo "TYPHON-LIVE: $stage.target reached; gdm=$(systemctl is-active gdm.service 2>/dev/null); system=$(systemctl is-system-running 2>/dev/null)"
  if [ "$stage" = graphical ]; then
    echo "TYPHON-LIVE: failed units:"
    systemctl --failed --no-legend --plain 2>/dev/null
    if ! systemctl -q is-active gdm.service; then
      journalctl -b -u gdm.service --no-pager -n 50 2>/dev/null
    fi
    echo "TYPHON-LIVE: sessions:"
    loginctl list-sessions --no-legend 2>/dev/null
    echo "TYPHON-LIVE: desktop=$desktop"
    if [ "$desktop" != inactive ]; then
      echo "TYPHON-LIVE: failed user units:"
      user_systemctl --failed --no-legend --plain
    fi
    echo "TYPHON-LIVE: done"
  fi
} | timeout 10 tee /dev/ttyS0 >/dev/null 2>&1 || true
EOF
chmod 755 "$ROOTFS/usr/libexec/typhon/typhon-live-report"
for stage in multi-user graphical; do
  cat > "$ROOTFS/etc/systemd/system/typhon-live-report-$stage.service" <<EOF
[Unit]
Description=Report the live boot ($stage.target) on the serial port
ConditionKernelCommandLine=boot=live
After=$stage.target

[Service]
Type=oneshot
ExecStart=/usr/libexec/typhon/typhon-live-report $stage

[Install]
WantedBy=$stage.target
EOF
  mkdir -p "$ROOTFS/etc/systemd/system/$stage.target.wants"
  ln -sf "../typhon-live-report-$stage.service" "$ROOTFS/etc/systemd/system/$stage.target.wants/typhon-live-report-$stage.service"
done

log "=== [8/9] Dọn rootfs, initramfs ==="
rm -f "$ROOTFS/usr/sbin/policy-rc.d"
typhon_live_hygiene
mkdir -p "$ROOTFS/usr/libexec/typhon"
cat > "$ROOTFS/usr/libexec/typhon/gis-first-login-guard" <<'EOF'
#!/bin/sh
# Skip the first-login user wizard on the live USB (boot=live); run the real command otherwise.
grep -q 'boot=live' /proc/cmdline 2>/dev/null && exit 0
exec "$@"
EOF
chmod 755 "$ROOTFS/usr/libexec/typhon/gis-first-login-guard"
for f in "$ROOTFS"/etc/xdg/autostart/gnome-initial-setup*.desktop; do
  [ -f "$f" ] || continue
  sed -i 's|^Exec=\(.*\)$|Exec=/usr/libexec/typhon/gis-first-login-guard \1|' "$f"
  log "Đã bọc wizard lần đầu bằng guard live: $(basename "$f")"
done
[ -n "$(ls "$ROOTFS"/etc/xdg/autostart/gnome-initial-setup*.desktop 2>/dev/null)" ] || \
  log "CẢNH BÁO: không thấy autostart của gnome-initial-setup; chưa có wizard tạo user cho máy đã cài"
# Calamares settings and launcher (core/build/installer); the packages are in the list.
cp -R "$BUILD_SRC/installer/rootfs/." "$ROOTFS/"
in_chroot dpkg-query -W -f='${Package}\t${Version}\n' > "$ISO_DIR/live/filesystem.manifest"
in_chroot apt-get clean
cleanup_mounts
trap - EXIT
if [ "${TYPHON_MANIFEST_ONLY:-0}" = 1 ]; then
  cp "$ISO_DIR/live/filesystem.manifest" "$OUT_DIR/typhon-$TYPHON_VERSION-amd64.manifest"
  log "XONG: $OUT_DIR/typhon-$TYPHON_VERSION-amd64.manifest (không tạo ISO)"
  exit 0
fi
# The installed system must get updates: leave the snapshot used for the build behind.
write_debian_sources https://deb.debian.org/debian https://security.debian.org/debian-security
rm -f "$ROOTFS/etc/apt/apt.conf.d/99typhon-build"
rm -f "$ROOTFS/etc/resolv.conf"
if [ -n "$RESOLV_LINK" ]; then
  ln -s "$RESOLV_LINK" "$ROOTFS/etc/resolv.conf"
else
  ln -s ../run/systemd/resolve/stub-resolv.conf "$ROOTFS/etc/resolv.conf"
fi
rm -rf "$ROOTFS/var/lib/apt/lists/"* "$ROOTFS/var/cache/apt/"*.bin

log "=== [9/9] SquashFS, GRUB, ISO ==="
KERNEL=$(ls -1 "$ROOTFS"/boot/vmlinuz-* | sort -V | tail -n 1)
KVER="${KERNEL##*/vmlinuz-}"
INITRD="$ROOTFS/boot/initrd.img-$KVER"
[ -f "$INITRD" ] || { echo "LỖI: thiếu initrd cho kernel $KVER" >&2; exit 1; }
cp "$KERNEL" "$ISO_DIR/live/vmlinuz"
cp "$INITRD" "$ISO_DIR/live/initrd"
mkdir -p "$ISO_DIR/.disk"
echo "Typhon $TYPHON_VERSION amd64 ($SUITE)" > "$ISO_DIR/.disk/info"
typhon_make_squashfs
typhon_write_grub_cfg
typhon_write_md5sums
grub-mkrescue -o "$OUT_DIR/$ISO_NAME" "$ISO_DIR" -- -volid "$VOLID"
cp "$ISO_DIR/live/filesystem.manifest" "$OUT_DIR/typhon-$TYPHON_VERSION-amd64.manifest"
(cd "$OUT_DIR" && sha256sum "$ISO_NAME" > SHA256SUMS)
log "Debian $SUITE, kernel $KVER, $(wc -l < "$ISO_DIR/live/filesystem.manifest") gói"
ls -lh "$OUT_DIR"
log "XONG: $OUT_DIR/$ISO_NAME"
