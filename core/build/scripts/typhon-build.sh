#!/usr/bin/env bash
# typhon-build: builds the Typhon live ISO from a package list (RUST-PLAN B1, M2), not from the
# builder's running system. Runs as root on any recent Ubuntu (the GitHub runner included):
#   debootstrap Ubuntu (TYPHON_SUITE, default stonking) -> apt packages from
#   core/build/packages/typhon-$TYPHON_VERSION.list -> typhon-desktop .deb -> Typhon identity,
#   apps, icons, live hygiene (lib-typhon-rootfs.sh, shared with build-typhon-iso.sh) ->
#   squashfs (zstd) -> GRUB menu -> grub-mkrescue ISO (BIOS + UEFI) + SHA256SUMS + manifest.
#
# Environment:
#   TYPHON_DESKTOP_DEB  path to typhon-desktop_*.deb (required)
#   TYPHON_VERSION      default 1.0.1
#   TYPHON_SUITE        Ubuntu codename, default stonking; falls back to the newest one the
#                       mirror has if it is missing
#   TYPHON_MIRROR       default http://archive.ubuntu.com/ubuntu
#   TYPHON_PKG_LIST     default core/build/packages/typhon-$TYPHON_VERSION.list
#   TYPHON_CHROME       1 (default) adds Google's apt repository and installs google-chrome-stable
#   TYPHON_WORK_DIR     default /var/tmp/typhon-build (needs ~15 GB)
#   TYPHON_OUT_DIR      default core/build/release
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
SUITE="${TYPHON_SUITE:-stonking}"
MIRROR="${TYPHON_MIRROR:-http://archive.ubuntu.com/ubuntu}"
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

log "=== [1/9] Công cụ trên máy dựng ==="
apt-get update -qq
apt-get install -y --no-install-recommends debootstrap squashfs-tools xorriso mtools \
  grub-efi-amd64-bin grub-pc-bin grub-common python3 curl ca-certificates gtk-update-icon-cache \
  ubuntu-keyring

log "=== [2/9] Chọn bản Ubuntu ==="
has_suite() { curl -fsI --retry 3 "$MIRROR/dists/$1/Release" >/dev/null 2>&1; }
if has_suite "$SUITE"; then
  log "Mirror có $SUITE"
else
  # meta-release lists the releases; take the highest Version the mirror really serves.
  NEWEST=""
  best_ver=""
  for s in $(curl -fsSL --retry 3 https://changelogs.ubuntu.com/meta-release-development \
               https://changelogs.ubuntu.com/meta-release 2>/dev/null | sed -n 's/^Dist: //p' | sort -u); do
    v="$(curl -fsSL "$MIRROR/dists/$s/Release" 2>/dev/null | sed -n 's/^Version: //p')" || continue
    [ -n "$v" ] || continue
    if [ -z "$best_ver" ] || [ "$(printf '%s\n%s\n' "$best_ver" "$v" | sort -V | tail -n 1)" = "$v" ]; then
      best_ver="$v"; NEWEST="$s"
    fi
  done
  [ -n "$NEWEST" ] || { echo "LỖI: mirror không có $SUITE và không tìm được bản nào khác" >&2; exit 1; }
  log "CẢNH BÁO: mirror $MIRROR không có $SUITE; dùng bản mới nhất có: $NEWEST ($best_ver)"
  SUITE="$NEWEST"
fi
# debootstrap from an older host may not know a newer codename; every Ubuntu release uses the
# same script as gutsy.
if [ ! -e "/usr/share/debootstrap/scripts/$SUITE" ]; then
  ln -s gutsy "/usr/share/debootstrap/scripts/$SUITE"
  log "debootstrap chưa biết $SUITE, dùng script gutsy"
fi

log "=== [3/9] debootstrap $SUITE vào $ROOTFS ==="
if mountpoint -q "$ROOTFS/proc" 2>/dev/null; then cleanup_mounts; fi
rm -rf "$WORK_DIR"
mkdir -p "$ROOTFS" "$ISO_DIR/casper" "$ISO_DIR/boot/grub" "$OUT_DIR"
debootstrap --arch=amd64 --components=main,restricted,universe,multiverse \
  --keyring=/usr/share/keyrings/ubuntu-archive-keyring.gpg "$SUITE" "$ROOTFS" "$MIRROR"

rm -f "$ROOTFS/etc/apt/sources.list"
cat > "$ROOTFS/etc/apt/sources.list.d/ubuntu.sources" <<EOF
Types: deb
URIs: $MIRROR
Suites: $SUITE $SUITE-updates $SUITE-backports
Components: main restricted universe multiverse
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg

Types: deb
URIs: http://security.ubuntu.com/ubuntu
Suites: $SUITE-security
Components: main restricted universe multiverse
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg
EOF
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
SKIPPED=()
while read -r p; do
  [ -n "$p" ] || continue
  # A package or a virtual package the archive provides.
  if in_chroot apt-cache show "$p" >/dev/null 2>&1 || \
     [ -n "$(in_chroot apt-cache showpkg "$p" 2>/dev/null | sed -n '/^Reverse Provides:/,$p' | sed 1d)" ]; then
    WANT+=("$p")
  else
    SKIPPED+=("$p")
  fi
done < <(sed 's/#.*//; s/[[:space:]]//g' "$PKG_LIST")
[ "${#SKIPPED[@]}" -eq 0 ] || log "CẢNH BÁO: kho $SUITE không có, bỏ qua: ${SKIPPED[*]}"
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
if [ -f "$BUILD_SRC/plymouth/typhon-boot/typhon-boot.plymouth" ]; then
  mkdir -p "$ROOTFS/usr/share/plymouth/themes/typhon-boot"
  cp -a "$BUILD_SRC/plymouth/typhon-boot/." "$ROOTFS/usr/share/plymouth/themes/typhon-boot/"
  install -Dm644 "$BUILD_SRC/configs/plymouthd.conf" "$ROOTFS/etc/plymouth/plymouthd.conf"
else
  log "CẢNH BÁO: không có theme Plymouth typhon-boot (ảnh không nằm trong git): dùng theme spinner/text của Ubuntu"
fi
install -Dm644 "$BUILD_SRC/configs/99-typhon-adblock.conf" "$ROOTFS/etc/systemd/resolved.conf.d/99-typhon-adblock.conf"
install -Dm644 "$BUILD_SRC/configs/95-typhon-adblock.json" "$ROOTFS/etc/opt/chrome/policies/managed/95-typhon-adblock.json"

# Typhon Center and TyHelp (Python front ends); the Rust helpers come from typhon-desktop in
# /usr/libexec/typhon, and the front ends still look in /usr/local/bin.
mkdir -p "$ROOTFS/usr/share/typhon/center/icons" "$ROOTFS/usr/local/bin"
cp "$BUILD_SRC/app-center/typhon_center.py" "$BUILD_SRC/app-center/rust_bridge.py" \
   "$BUILD_SRC/app-center/flathub_client.py" "$BUILD_SRC/app-center/catalog.py" \
   "$BUILD_SRC/app-center/installer.py" "$ROOTFS/usr/share/typhon/center/"
[ -d "$BUILD_SRC/app-center/icons" ] && cp -a "$BUILD_SRC/app-center/icons/." "$ROOTFS/usr/share/typhon/center/icons/"
for b in typhon-pkg-engine tyhelp-core typhon-airdrop-byhand; do
  [ -x "$ROOTFS/usr/libexec/typhon/$b" ] && ln -sf "/usr/libexec/typhon/$b" "$ROOTFS/usr/local/bin/$b"
done
install -Dm755 "$BUILD_SRC/tyhelp/tyhelp.py" "$ROOTFS/usr/libexec/typhon/tyhelp.py"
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

log "=== [7/9] Phiên live (casper) ==="
# casper creates this user at live boot and logs it in through GDM.
cat > "$ROOTFS/etc/casper.conf" <<'EOF'
# casper: live session of Typhon
export USERNAME="typhon"
export USERFULLNAME="Typhon Live"
export HOST="typhon"
export BUILD_SYSTEM="Ubuntu"
export FLAVOUR="Typhon"
EOF
# Live boot report on the first serial port, read by the CI boot test (vmtest). It writes one
# line per milestone and, if GDM is not up, the failed units. Live session only, and only when
# the port exists.
cat > "$ROOTFS/usr/libexec/typhon/typhon-live-report" <<'EOF'
#!/bin/sh
# typhon-live-report <stage>: one status line (and, when GDM is down, the failed units) on ttyS0.
[ -c /dev/ttyS0 ] || exit 0
stage="${1:-graphical}"
if [ "$stage" = graphical ]; then
  i=0
  while [ $i -lt 60 ] && ! systemctl -q is-active gdm.service; do i=$((i + 1)); sleep 2; done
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
    echo "TYPHON-LIVE: done"
  fi
} | timeout 10 tee /dev/ttyS0 >/dev/null 2>&1 || true
EOF
chmod 755 "$ROOTFS/usr/libexec/typhon/typhon-live-report"
for stage in multi-user graphical; do
  cat > "$ROOTFS/etc/systemd/system/typhon-live-report-$stage.service" <<EOF
[Unit]
Description=Report the live boot ($stage.target) on the serial port
ConditionKernelCommandLine=boot=casper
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
in_chroot dpkg-query -W -f='${Package}\t${Version}\n' > "$ISO_DIR/casper/filesystem.manifest"
in_chroot apt-get clean
cleanup_mounts
trap - EXIT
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
cp "$KERNEL" "$ISO_DIR/casper/vmlinuz"
cp "$INITRD" "$ISO_DIR/casper/initrd"
mkdir -p "$ISO_DIR/.disk"
echo "Typhon $TYPHON_VERSION amd64 ($SUITE)" > "$ISO_DIR/.disk/info"
typhon_make_squashfs
typhon_write_grub_cfg
typhon_write_md5sums
grub-mkrescue -o "$OUT_DIR/$ISO_NAME" "$ISO_DIR" -- -volid "$VOLID"
cp "$ISO_DIR/casper/filesystem.manifest" "$OUT_DIR/typhon-$TYPHON_VERSION-amd64.manifest"
(cd "$OUT_DIR" && sha256sum "$ISO_NAME" > SHA256SUMS)
log "Ubuntu $SUITE, kernel $KVER, $(wc -l < "$ISO_DIR/casper/filesystem.manifest") gói"
ls -lh "$OUT_DIR"
log "XONG: $OUT_DIR/$ISO_NAME"
