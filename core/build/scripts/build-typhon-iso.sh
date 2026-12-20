#!/usr/bin/env bash
# Typhon ISO Builder + GPG Release Signer (TYPHON_VERSION, default 1.0.1)
# Builds a clean, bootable UEFI/BIOS Live ISO from the running system without modifying the host OS.
# TYPHON_DESKTOP_DEB=<path to typhon-desktop_*.deb> installs the desktop layer (extensions, themes,
# daemons, user units) from that package (core/packaging/typhon-desktop) instead of copying files.
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
  echo "Chạy với quyền sudo: sudo $0"
  exit 1
fi

# The ISO is a copy of this system, so an Ubuntu host would give an Ubuntu ISO.
if grep -qs '^Origin: Ubuntu' /var/lib/apt/lists/*InRelease; then
  echo "LỖI: máy này dùng kho Ubuntu. Typhon dựng trên Debian: dùng typhon-build.sh" >&2
  exit 1
fi

# The build tree is the folder above this script, so any user (or CI) can build.
BUILD_SRC="$(cd "$(dirname "$0")/.." && pwd)"
SIGN_USER="${SUDO_USER:-root}"
WORK_DIR="/var/tmp/typhon-iso-work"
ROOTFS="$WORK_DIR/rootfs"
ISO_DIR="$WORK_DIR/iso"
OUT_DIR="$BUILD_SRC/release"
TYPHON_VERSION="${TYPHON_VERSION:-1.0.1}"
ISO_NAME="typhon-$TYPHON_VERSION-amd64.iso"
VOLID="TYPHON_${TYPHON_VERSION//./_}"

mkdir -p "$ROOTFS" "$ISO_DIR/live" "$ISO_DIR/boot/grub" "$OUT_DIR"
# Shared rootfs steps (identity, typhon-desktop, icons, live hygiene, squashfs, GRUB menu).
# shellcheck source=lib-typhon-rootfs.sh
. "$BUILD_SRC/scripts/lib-typhon-rootfs.sh"

echo "=== [1/7] Kiểm tra công cụ build ISO ==="
apt-get update -qq
apt-get install -y --no-install-recommends squashfs-tools xorriso mtools grub-efi-amd64-bin grub-pc-bin grub-common ovmf live-boot live-config live-config-systemd user-setup 2>/dev/null || \
  apt-get install -y --no-install-recommends squashfs-tools xorriso mtools grub-efi-amd64-bin grub-pc-bin grub-common live-boot live-config live-config-systemd user-setup

echo "=== [2/7] Tạo bản sao sạch hệ thống vào chroot (không đụng máy thật) ==="
rsync -aHAX --delete \
  --exclude='/dev/*' \
  --exclude='/proc/*' \
  --exclude='/sys/*' \
  --exclude='/tmp/*' \
  --exclude='/run/*' \
  --exclude='/mnt/*' \
  --exclude='/media/*' \
  --exclude='/lost+found' \
  --exclude='/var/tmp/*' \
  --exclude='/var/cache/apt/archives/*.deb' \
  --exclude='/home/*' \
  --exclude='/root/*' \
  --exclude='/swapfile' \
  --exclude='/snap/*' \
  --exclude='/boot/efi/*' \
  --exclude='/var/lib/bluetooth/*' \
  --exclude='/etc/NetworkManager/system-connections/*' \
  --exclude='/var/lib/NetworkManager/*' \
  --exclude='/var/log/*' \
  / "$ROOTFS/"

mkdir -p "$ROOTFS"/{dev,proc,sys,tmp,run,mnt,media,home,root}
chmod 1777 "$ROOTFS/tmp"

echo "=== [3/7] Nạp nhận diện Typhon $TYPHON_VERSION, Plymouth Boot, Typhon Center, TyHelp (cố định), AirDrop ByHand ==="
typhon_rootfs_identity

# Logo & default embossed wallpaper
install -Dm644 "$BUILD_SRC/assets/typhon-logo.png" "$ROOTFS/usr/share/pixmaps/typhon-logo.png"
install -Dm644 "$BUILD_SRC/assets/typhon-logo-512.png" "$ROOTFS/usr/share/icons/hicolor/512x512/apps/typhon-logo.png"
install -Dm644 "$BUILD_SRC/assets/typhon-wallpaper.png" "$ROOTFS/usr/share/backgrounds/typhon/typhon-wallpaper.png"

# AdGuard DNS + Chrome uBlock Origin Lite Policy
install -Dm644 "$BUILD_SRC/configs/99-typhon-emoji.dconf" "$ROOTFS/etc/dconf/db/local.d/99-typhon-emoji"
install -Dm644 "$BUILD_SRC/configs/99-typhon-adblock.conf" "$ROOTFS/etc/systemd/resolved.conf.d/99-typhon-adblock.conf"
install -Dm644 "$BUILD_SRC/configs/95-typhon-adblock.json" "$ROOTFS/etc/opt/chrome/policies/managed/95-typhon-adblock.json"
install -Dm644 "$BUILD_SRC/configs/chrome-policies/typhon.json" "$ROOTFS/etc/opt/chrome/policies/managed/typhon.json"

# Exclusive Typhon Boot Animation (Plymouth)
rm -rf "$ROOTFS/usr/share/plymouth/themes/typhon-boot"
mkdir -p "$ROOTFS/usr/share/plymouth/themes/typhon-boot"
cp -a "$BUILD_SRC/plymouth/typhon-boot/." "$ROOTFS/usr/share/plymouth/themes/typhon-boot/"
install -Dm644 "$BUILD_SRC/configs/plymouthd.conf" "$ROOTFS/etc/plymouth/plymouthd.conf"

# Typhon Center (Rust engine + GTK4 store + 20 official macOS-squircle icons)
mkdir -p "$ROOTFS/usr/share/typhon/center/icons"
cp "$BUILD_SRC/app-center/typhon_center.py" \
   "$BUILD_SRC/app-center/rust_bridge.py" \
   "$BUILD_SRC/app-center/flathub_client.py" \
   "$ROOTFS/usr/share/typhon/center/"
cp -a "$BUILD_SRC/app-center/icons/." "$ROOTFS/usr/share/typhon/center/icons/"
install -Dm755 "$BUILD_SRC/../rust/target/release/typhon-pkg-engine" "$ROOTFS/usr/local/bin/typhon-pkg-engine"
install -Dm644 "$BUILD_SRC/assets/typhon-center-icon.png" "$ROOTFS/usr/share/typhon/center/typhon-center-icon.png"


# TyHelp (Permanent system recovery & diagnostics app — locked non-removable)
mkdir -p "$ROOTFS/usr/libexec/typhon"
install -Dm755 "$BUILD_SRC/../rust/target/release/tyhelp-core" "$ROOTFS/usr/libexec/typhon/tyhelp-core"
# One-click repair (GRUB entry + typhon-help CLI); the Help app (yelp, patched) shows it and runs it.
install -Dm755 "$BUILD_SRC/../system/repair/typhon-help" "$ROOTFS/usr/local/bin/typhon-help"
ln -sf /usr/local/bin/typhon-help "$ROOTFS/usr/local/bin/typhon-repair"
install -Dm755 "$BUILD_SRC/../system/repair/typhon-boot-repair" "$ROOTFS/usr/libexec/typhon/boot-repair"
install -Dm755 "$BUILD_SRC/../system/repair/42_typhon" "$ROOTFS/etc/grub.d/42_typhon"
install -Dm644 "$BUILD_SRC/../system/repair/typhon-boot-repair.target" "$ROOTFS/etc/systemd/system/typhon-boot-repair.target"
install -Dm644 "$BUILD_SRC/../system/repair/typhon-boot-repair.service" "$ROOTFS/etc/systemd/system/typhon-boot-repair.service"
install -Dm644 "$BUILD_SRC/../system/repair/io.typhon.help.boot-repair.policy" \
  "$ROOTFS/usr/share/polkit-1/actions/io.typhon.help.boot-repair.policy"
# Error reports stay on by default; TyHelp has a switch that turns them off through this helper.
install -Dm755 "$BUILD_SRC/tyhelp/telemetry-toggle" "$ROOTFS/usr/libexec/typhon/telemetry-toggle"
install -Dm644 "$BUILD_SRC/tyhelp/org.typhon.telemetry-toggle.policy" \
  "$ROOTFS/usr/share/polkit-1/actions/org.typhon.telemetry-toggle.policy"

# AirDrop ByHand (Rust daemon + webcam hand worker + Dynamic Island Settings)
mkdir -p "$ROOTFS/usr/share/typhon/airdrop-byhand"
install -Dm755 "$BUILD_SRC/../rust/target/release/typhon-airdrop-byhand" "$ROOTFS/usr/local/bin/typhon-airdrop-byhand"
install -Dm755 "$BUILD_SRC/settings/typhon_island_settings.py" "$ROOTFS/usr/share/typhon/airdrop-byhand/typhon_island_settings.py"
ISLE_SRC="${ISLE_SRC:-$BUILD_SRC/../isle-airshare}"
# The camera worker lives in git (core/share); the model file (~7.8 MB) is not
# in git and still comes from ISLE_SRC. Prefer the git copy of the worker.
CAM_SRC="$BUILD_SRC/../share/typhon/airdrop-byhand/airdrop-cam.py"
[ -f "$CAM_SRC" ] || CAM_SRC="$ISLE_SRC/airdrop-cam.py"
[ -f "$CAM_SRC" ] && install -Dm644 "$CAM_SRC" "$ROOTFS/usr/share/typhon/airdrop-byhand/airdrop-cam.py"
if [ -f "$ISLE_SRC/hand_landmarker.task" ]; then
  install -Dm644 "$ISLE_SRC/hand_landmarker.task" "$ROOTFS/usr/share/typhon/airdrop-byhand/hand_landmarker.task"
else
  echo "WARN: hand_landmarker.task not found in $ISLE_SRC; ShareByHand gestures will not work" >&2
fi
# NOTE: no .venv with mediapipe/opencv is created here; the daemon falls back to
# /usr/bin/python3, which only works if those modules are installed system-wide.

# Pre-installed Facebook WebApp (with official macOS-squircle icon)
install -Dm644 "$BUILD_SRC/app-center/icons/facebook.png" "$ROOTFS/usr/share/typhon/center/icons/facebook.png"

# Menu entries: Typhon Center, TyHelp, Dynamic Island settings, Facebook web app.
typhon_desktop_entries

# Rename macos power services cleanly to typhon inside chroot
if [ -f "$ROOTFS/etc/systemd/system/macos-hw-power-boot.service" ]; then
  mv "$ROOTFS/etc/systemd/system/macos-hw-power-boot.service" "$ROOTFS/etc/systemd/system/typhon-power-boot.service"
fi

# Pseudo filesystems for the chroot. Mounted here already because installing the typhon-desktop
# package below runs its maintainer scripts inside the chroot.
typhon_chroot_mount
trap cleanup_mounts EXIT

# Dock pins Nautilus, Settings and Chrome. The rootfs is a copy of this host, which has none of
# them, so install them into the chroot. Any failure stops the build (set -e).
in_chroot() { chroot "$ROOTFS" env DEBIAN_FRONTEND=noninteractive LC_ALL=C.UTF-8 "$@"; }
# DNS inside the chroot: on WSL the host resolv.conf links into /mnt/wsl, which does not exist in
# the chroot, so apt failed to resolve the mirror. Use a real copy for the apt steps.
RESOLV_LINK="$(readlink "$ROOTFS/etc/resolv.conf" || true)"
rm -f "$ROOTFS/etc/resolv.conf"
cp -L /etc/resolv.conf "$ROOTFS/etc/resolv.conf" 2>/dev/null || true
grep -q '^nameserver' "$ROOTFS/etc/resolv.conf" 2>/dev/null || \
  printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n' > "$ROOTFS/etc/resolv.conf"
in_chroot apt-get update
in_chroot apt-get install -y --no-install-recommends nautilus gnome-control-center yaru-theme-gtk

# Chrome from Google's repository (same source as typhon-build.sh). Policy 95-typhon-adblock.json
# force-installs uBlock Origin Lite into it.
mkdir -p "$ROOTFS/usr/share/keyrings" "$ROOTFS/etc/apt/sources.list.d"
curl -fsSL --retry 3 https://dl.google.com/linux/linux_signing_key.pub \
  -o "$ROOTFS/usr/share/keyrings/google-chrome.asc"
printf 'Types: deb\nURIs: https://dl.google.com/linux/chrome/deb/\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /usr/share/keyrings/google-chrome.asc\n' \
  > "$ROOTFS/etc/apt/sources.list.d/google-chrome.sources"
in_chroot apt-get update
in_chroot apt-get install -y --no-install-recommends google-chrome-stable
# Chrome's postinst adds its own .list for the same repository; keep one source.
rm -f "$ROOTFS/etc/apt/sources.list.d/google-chrome.list"

# The live ISO needs a kernel and initrd. WSL has no /boot kernel (it boots Windows' kernel), so
# the chroot has none. linux-image-amd64 is signed by Debian and gives a Secure Boot kernel.
in_chroot apt-get install -y --no-install-recommends linux-image-amd64
ls "$ROOTFS"/boot/vmlinuz-*-amd64 >/dev/null 2>&1 || { echo "LỖI: chưa có kernel Debian trong chroot" >&2; exit 1; }
ls "$ROOTFS"/boot/initrd.img-*-amd64 >/dev/null 2>&1 || { echo "LỖI: chưa có initrd Debian trong chroot" >&2; exit 1; }

# Put the original resolv.conf link back (same as typhon-build.sh).
rm -f "$ROOTFS/etc/resolv.conf"
if [ -n "$RESOLV_LINK" ]; then
  ln -s "$RESOLV_LINK" "$ROOTFS/etc/resolv.conf"
else
  ln -s ../run/systemd/resolve/stub-resolv.conf "$ROOTFS/etc/resolv.conf"
fi

typhon_vendor_art
typhon_ext_vars
TYPHON_DESKTOP_DEB="${TYPHON_DESKTOP_DEB:-}"

if [ -n "$TYPHON_DESKTOP_DEB" ]; then
  typhon_install_desktop_deb "$TYPHON_DESKTOP_DEB"
else
  # Fallback without the package: copy the files the old way.
  # System-wide default GNOME schema override (wallpaper, dark theme, dock favorites)
  install -Dm644 "$OVERRIDE" "$ROOTFS/usr/share/glib-2.0/schemas/99-typhon-defaults.gschema.override"

  # GNOME Shell loads extensions only from /usr/share/gnome-shell/extensions/<uuid> or from the
  # user's own home. 1.0.0 kept the Typhon look (Dynamic Island, User Themes, Blur my Shell, magic
  # lamp) in /usr/share/typhon/core and in the builder's home, which the rsync above leaves out,
  # so the live user got none of them. Install them system-wide. The repository copy
  # (core/desktop/extensions) wins, then the builder's home, then /usr/share/typhon/core.
  # They go to /usr/local/share, which GNOME searches before /usr/share and apt never touches.
  mkdir -p "$SYS_EXT"
  BUILDER_HOME="$(getent passwd "$SIGN_USER" | cut -d: -f6)"
  HOME_EXT="${TYPHON_EXT_SRC:-$BUILDER_HOME/.local/share/gnome-shell/extensions}"
  REPO_EXT="$BUILD_SRC/../desktop/extensions"
  for src in "$REPO_EXT"/*/ "$HOME_EXT"/*/ "$ROOTFS"/usr/share/typhon/core/*/; do
    src="${src%/}"
    [ -f "$src/metadata.json" ] || continue
    uuid="$(ext_uuid "$src")" || continue
    [ -n "$uuid" ] || continue
    # Take only the extensions Typhon enables, never the builder's personal ones.
    [[ "$ENABLED_EXT" == *" $uuid "* ]] || continue
    [ -e "$SYS_EXT/$uuid" ] && continue  # first source wins
    # -L: a symlinked extension in the builder's home must ship as real files, not a dead link.
    cp -aL "$src" "$SYS_EXT/$uuid"
    find "$SYS_EXT/$uuid" -name '*.orig' -delete
    chown -R root:root "$SYS_EXT/$uuid"
    chmod -R u+rwX,go+rX,go-w "$SYS_EXT/$uuid"
    # The repository keeps only the schema sources, not gschemas.compiled.
    if [ -d "$SYS_EXT/$uuid/schemas" ]; then
      chroot "$ROOTFS" glib-compile-schemas "/usr/local/share/gnome-shell/extensions/$uuid/schemas"
    fi
    echo "Extension hệ thống: $uuid"
  done
fi

typhon_rootfs_desktop_cleanup

typhon_check_image strict

# Without the package: default user skeleton auto-enables the AirDrop ByHand user service (1.0.0).
if [ -z "$TYPHON_DESKTOP_DEB" ]; then
  mkdir -p "$ROOTFS/etc/skel/.config/systemd/user"
  cat > "$ROOTFS/etc/skel/.config/systemd/user/airdrop-byhand.service" <<'EOF'
[Unit]
Description=Typhon AirDrop ByHand Daemon (Rust)
PartOf=graphical-session.target
After=graphical-session.target

[Service]
Type=simple
ExecStart=/usr/local/bin/typhon-airdrop-byhand
Restart=on-failure
RestartSec=3

[Install]
WantedBy=graphical-session.target
EOF
  mkdir -p "$ROOTFS/etc/skel/.config/systemd/user/graphical-session.target.wants"
  ln -sf ../airdrop-byhand.service "$ROOTFS/etc/skel/.config/systemd/user/graphical-session.target.wants/airdrop-byhand.service"
fi

# No WhiteSur icon theme in this image (imitation-style theme; it ships third-party logos).
# The default icon theme is Adwaita, pulled in by gnome-control-center and nautilus above.

echo "=== [4/7] Chroot: Gỡ toàn bộ app bảo mật & chỉnh sửa chuyên nghiệp, cập nhật Plymouth & initramfs ==="

typhon_live_hygiene

cleanup_mounts
trap - EXIT

echo "=== [5/7] Đóng gói kernel, initrd và nén SquashFS (ZSTD) ==="
KERNEL=$(ls -1 "$ROOTFS"/boot/vmlinuz-* | sort -V | tail -n 1)
# The initrd must belong to the same kernel version, not just sort last on its own.
KVER="${KERNEL##*/vmlinuz-}"
INITRD="$ROOTFS/boot/initrd.img-$KVER"
[ -f "$INITRD" ] || { echo "Thiếu initrd cho kernel $KVER" >&2; exit 1; }

# Secure Boot: sign the kernel with the Typhon MOK key (created once in $BUILD_SRC/keys, keep it
# private and out of git). Users enroll keys/typhon-mok.der once with mokutil; the ISO ships it.
KEY_DIR="${TYPHON_KEY_DIR:-$BUILD_SRC/keys}"
if [ ! -f "$KEY_DIR/typhon-mok.key" ]; then
  mkdir -p "$KEY_DIR" && chmod 700 "$KEY_DIR"
  openssl req -new -x509 -newkey rsa:2048 -nodes -days 3650 -sha256 \
    -subj "/CN=Typhon Kernel Signing/" \
    -keyout "$KEY_DIR/typhon-mok.key" -out "$KEY_DIR/typhon-mok.crt"
  openssl x509 -in "$KEY_DIR/typhon-mok.crt" -outform DER -out "$KEY_DIR/typhon-mok.der"
  chmod 600 "$KEY_DIR/typhon-mok.key"
fi
command -v sbsign >/dev/null || apt-get install -y --no-install-recommends sbsigntool
sbsign --key "$KEY_DIR/typhon-mok.key" --cert "$KEY_DIR/typhon-mok.crt" \
  --output "$KERNEL.signed" "$KERNEL"
mv "$KERNEL.signed" "$KERNEL"
install -Dm644 "$KEY_DIR/typhon-mok.der" "$ISO_DIR/typhon-mok.der"
install -Dm644 "$KEY_DIR/typhon-mok.der" "$ROOTFS/usr/share/typhon/typhon-mok.der"

# With Secure Boot on, firmware trusts only Microsoft-signed shim -> Debian-signed GRUB ->
# a kernel signed by Debian or an enrolled MOK. A fresh PC has no Typhon MOK yet, so the
# live ISO boots Debian's signed kernel when one is installed; the installed system
# keeps the MOK-signed Typhon kernel above.
LIVE_KERNEL="$KERNEL"; LIVE_INITRD="$INITRD"
if [ "${TYPHON_SECUREBOOT:-0}" = 1 ]; then
  SIGNED=$(ls -1 "$ROOTFS"/boot/vmlinuz-*-amd64 2>/dev/null | sort -V | tail -n 1 || true)
  if [ -n "$SIGNED" ] && [ -f "$ROOTFS/boot/initrd.img-${SIGNED##*/vmlinuz-}" ]; then
    LIVE_KERNEL="$SIGNED"; LIVE_INITRD="$ROOTFS/boot/initrd.img-${SIGNED##*/vmlinuz-}"
  else
    echo "CẢNH BÁO: không có kernel Debian đã ký; ISO chỉ boot Secure Boot khi đã enroll typhon-mok.der" >&2
  fi
fi
cp "$LIVE_KERNEL" "$ISO_DIR/live/vmlinuz"
cp "$LIVE_INITRD" "$ISO_DIR/live/initrd"

# Signed GRUB finds the ISO by this file; the 1.0.0 ISO had it, the script did not.
mkdir -p "$ISO_DIR/.disk"
echo "Typhon $TYPHON_VERSION amd64" > "$ISO_DIR/.disk/info"

typhon_make_squashfs

typhon_write_grub_cfg
typhon_write_md5sums

echo "=== [6/7] Tạo file ISO boot UEFI + BIOS ($ISO_NAME) ==="
if [ "${TYPHON_SECUREBOOT:-0}" != 1 ]; then
  grub-mkrescue -o "$OUT_DIR/$ISO_NAME" "$ISO_DIR" -- -volid "$VOLID"
else
  # Secure Boot ISO: shim (Microsoft-signed) + Debian-signed GRUB in the EFI image,
  # GRUB BIOS core for legacy boot, hybrid so it also works written to a USB stick.
  apt-get install -y --no-install-recommends shim-signed grub-efi-amd64-signed grub-pc-bin dosfstools mtools xorriso
  pick() { for f in "$@"; do [ -f "$f" ] && { echo "$f"; return; }; done; echo "Thiếu: $*" >&2; exit 1; }
  SHIM=$(pick /usr/lib/shim/shimx64.efi.signed.latest /usr/lib/shim/shimx64.efi.signed)
  MOKMGR=$(pick /usr/lib/shim/mmx64.efi.signed /usr/lib/shim/mmx64.efi)
  SGRUB=$(pick /usr/lib/grub/x86_64-efi-signed/gcdx64.efi.signed)

  EFI_IMG="$WORK_DIR/efiboot.img"
  rm -f "$EFI_IMG"
  mkfs.vfat -C "$EFI_IMG" 10240 >/dev/null
  mmd -i "$EFI_IMG" ::/EFI ::/EFI/BOOT ::/EFI/debian
  mcopy -i "$EFI_IMG" "$SHIM" ::/EFI/BOOT/BOOTX64.EFI
  mcopy -i "$EFI_IMG" "$SGRUB" ::/EFI/BOOT/grubx64.efi
  mcopy -i "$EFI_IMG" "$MOKMGR" ::/EFI/BOOT/mmx64.efi
  # Fallback in case the signed GRUB looks under /EFI/debian for its first config.
  printf 'search --no-floppy --set=root --file /.disk/info\nset prefix=($root)/boot/grub\nconfigfile $prefix/grub.cfg\n' > "$WORK_DIR/efi-grub.cfg"
  mcopy -i "$EFI_IMG" "$WORK_DIR/efi-grub.cfg" ::/EFI/debian/grub.cfg
  mcopy -i "$EFI_IMG" "$WORK_DIR/efi-grub.cfg" ::/EFI/BOOT/grub.cfg

  grub-mkstandalone -O i386-pc --format=i386-pc --install-modules="linux normal iso9660 biosdisk search part_msdos part_gpt all_video" \
    --modules="linux normal iso9660 biosdisk search" --locales="" --fonts="" \
    -o "$WORK_DIR/core.img" "boot/grub/grub.cfg=$ISO_DIR/boot/grub/grub.cfg"
  cat /usr/lib/grub/i386-pc/cdboot.img "$WORK_DIR/core.img" > "$WORK_DIR/bios.img"

  xorriso -as mkisofs -iso-level 3 -full-iso9660-filenames -volid "$VOLID" \
    -eltorito-boot boot/grub/bios.img -no-emul-boot -boot-load-size 4 -boot-info-table \
    --eltorito-catalog boot/grub/boot.cat --grub2-boot-info --grub2-mbr /usr/lib/grub/i386-pc/boot_hybrid.img \
    -eltorito-alt-boot -e EFI/efiboot.img -no-emul-boot \
    -append_partition 2 0xef "$EFI_IMG" \
    -output "$OUT_DIR/$ISO_NAME" \
    -graft-points "$ISO_DIR" /boot/grub/bios.img="$WORK_DIR/bios.img" /EFI/efiboot.img="$EFI_IMG"
fi

echo "=== [7/7] Tạo SHA256SUMS & Ký số GPG bản phát hành Typhon $TYPHON_VERSION ==="
cd "$OUT_DIR"
sha256sum "$ISO_NAME" > SHA256SUMS

# The release key is protected by a passphrase. Put it in a file readable only by the signer
# (chmod 600) and pass its path in TYPHON_GPG_PASSPHRASE_FILE; without it gpg asks for it.
GPG_PASS_ARGS=()
if [ -n "${TYPHON_GPG_PASSPHRASE_FILE:-}" ]; then
  GPG_PASS_ARGS=(--batch --pinentry-mode loopback --passphrase-file "$TYPHON_GPG_PASSPHRASE_FILE")
fi
# Ensure Typhon Release Signing GPG Key exists
if ! sudo -u "$SIGN_USER" gpg --list-secret-keys "Typhon Release Signing" >/dev/null 2>&1; then
  sudo -u "$SIGN_USER" gpg "${GPG_PASS_ARGS[@]}" --quick-generate-key "Typhon Release Signing (v1.0.0) <release@typhon.local>" ed25519 sign 2y
fi
sudo -u "$SIGN_USER" gpg "${GPG_PASS_ARGS[@]}" --armor --detach-sign --yes -u "Typhon Release Signing" "$ISO_NAME"
sudo -u "$SIGN_USER" gpg --armor --export "Typhon Release Signing" > "$OUT_DIR/typhon-release-key.gpg"
chown -R "$SIGN_USER": "$OUT_DIR"

ls -lh "$OUT_DIR"
echo "=== HOÀN TẤT ĐÓNG GÓI & KÝ SỐ TYPHON $TYPHON_VERSION ==="
