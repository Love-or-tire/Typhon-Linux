#!/usr/bin/env bash
# Typhon 1.0.0 ISO Builder + GPG Release Signer
# Builds a clean, bootable UEFI/BIOS Live ISO from the running system without modifying the host OS.
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
  echo "Chạy với quyền sudo: sudo $0"
  exit 1
fi

# The build tree is the folder above this script, so any user (or CI) can build.
BUILD_SRC="$(cd "$(dirname "$0")/.." && pwd)"
SIGN_USER="${SUDO_USER:-root}"
WORK_DIR="/var/tmp/typhon-iso-work"
ROOTFS="$WORK_DIR/rootfs"
ISO_DIR="$WORK_DIR/iso"
OUT_DIR="$BUILD_SRC/release"
ISO_NAME="typhon-1.0.0-amd64.iso"

mkdir -p "$ROOTFS" "$ISO_DIR/casper" "$ISO_DIR/boot/grub" "$OUT_DIR"

echo "=== [1/7] Kiểm tra công cụ build ISO ==="
apt-get update -qq
apt-get install -y --no-install-recommends squashfs-tools xorriso mtools grub-efi-amd64-bin grub-pc-bin grub-common ovmf casper 2>/dev/null || \
  apt-get install -y --no-install-recommends squashfs-tools xorriso mtools grub-efi-amd64-bin grub-pc-bin grub-common casper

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

echo "=== [3/7] Nạp nhận diện Typhon 1.0.0, Plymouth Boot, Typhon Center, TyHelp (cố định), AirDrop ByHand ==="
# Branding & OS identity
install -Dm644 "$BUILD_SRC/configs/os-release" "$ROOTFS/etc/os-release"
install -Dm644 "$BUILD_SRC/configs/os-release" "$ROOTFS/usr/lib/os-release"
echo "typhon" > "$ROOTFS/etc/hostname"
# Everything the user reads says Typhon: login banner, lsb_release, the GRUB menu.
printf 'Typhon 1.0.0 \\n \\l\n\n' > "$ROOTFS/etc/issue"
printf 'Typhon 1.0.0\n' > "$ROOTFS/etc/issue.net"
cat > "$ROOTFS/etc/lsb-release" <<'EOF'
DISTRIB_ID=Typhon
DISTRIB_RELEASE=1.0.0
DISTRIB_CODENAME=stonking
DISTRIB_DESCRIPTION="Typhon 1.0.0"
EOF
if [ -f "$ROOTFS/etc/default/grub" ]; then
  sed -i 's/^GRUB_DISTRIBUTOR=.*/GRUB_DISTRIBUTOR="Typhon"/' "$ROOTFS/etc/default/grub"
fi
# Ubuntu's message-of-the-day news and ads have no place on Typhon.
rm -f "$ROOTFS/etc/update-motd.d/10-help-text" "$ROOTFS/etc/update-motd.d/50-motd-news" \
      "$ROOTFS/etc/update-motd.d/91-contract-ua-esm-status"

# Logo & default embossed wallpaper
install -Dm644 "$BUILD_SRC/assets/typhon-logo.png" "$ROOTFS/usr/share/pixmaps/typhon-logo.png"
install -Dm644 "$BUILD_SRC/assets/typhon-logo-512.png" "$ROOTFS/usr/share/icons/hicolor/512x512/apps/typhon-logo.png"
install -Dm644 "$BUILD_SRC/assets/typhon-wallpaper.png" "$ROOTFS/usr/share/backgrounds/typhon/typhon-wallpaper.png"

# AdGuard DNS + Chrome uBlock Origin Lite Policy
install -Dm644 "$BUILD_SRC/configs/99-typhon-adblock.conf" "$ROOTFS/etc/systemd/resolved.conf.d/99-typhon-adblock.conf"
rm -f "$ROOTFS/etc/systemd/resolved.conf.d/95-ubuntu-macos-dns.conf"
install -Dm644 "$BUILD_SRC/configs/95-typhon-adblock.json" "$ROOTFS/etc/opt/chrome/policies/managed/95-typhon-adblock.json"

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
install -Dm755 "$BUILD_SRC/rust-core/target/release/typhon-pkg-engine" "$ROOTFS/usr/local/bin/typhon-pkg-engine"
install -Dm644 "$BUILD_SRC/assets/typhon-center-icon.png" "$ROOTFS/usr/share/typhon/center/typhon-center-icon.png"

cat > "$ROOTFS/usr/share/applications/typhon-center.desktop" <<'EOF'
[Desktop Entry]
Version=1.0
Type=Application
Name=Typhon Center
Comment=Kho ứng dụng & Game Windows 1-chạm
Exec=python3 /usr/share/typhon/center/typhon_center.py
Icon=/usr/share/typhon/center/typhon-center-icon.png
Terminal=false
Categories=System;PackageManager;
StartupWMClass=org.typhon.Center
EOF

# TyHelp (Permanent system recovery & diagnostics app — locked non-removable)
mkdir -p "$ROOTFS/usr/libexec/typhon"
install -Dm755 "$BUILD_SRC/rust-core/target/release/tyhelp-core" "$ROOTFS/usr/libexec/typhon/tyhelp-core"
install -Dm755 "$BUILD_SRC/tyhelp/tyhelp.py" "$ROOTFS/usr/libexec/typhon/tyhelp.py"
# Error reports stay on by default; TyHelp has a switch that turns them off through this helper.
install -Dm755 "$BUILD_SRC/tyhelp/telemetry-toggle" "$ROOTFS/usr/libexec/typhon/telemetry-toggle"
install -Dm644 "$BUILD_SRC/tyhelp/org.typhon.telemetry-toggle.policy" \
  "$ROOTFS/usr/share/polkit-1/actions/org.typhon.telemetry-toggle.policy"
cat > "$ROOTFS/usr/share/applications/tyhelp.desktop" <<'EOF'
[Desktop Entry]
Version=1.0
Type=Application
Name=TyHelp
Comment=Chẩn đoán, tự sửa chữa và khôi phục hệ thống Typhon
Exec=python3 /usr/libexec/typhon/tyhelp.py
Icon=/usr/share/icons/hicolor/512x512/apps/typhon-logo.png
Terminal=false
Categories=System;Settings;
StartupWMClass=org.typhon.TyHelp
X-Typhon-Essential=true
EOF

# AirDrop ByHand (Rust daemon + webcam hand worker + Dynamic Island Settings)
mkdir -p "$ROOTFS/usr/share/typhon/airdrop-byhand"
install -Dm755 "$BUILD_SRC/rust-core/target/release/typhon-airdrop-byhand" "$ROOTFS/usr/local/bin/typhon-airdrop-byhand"
install -Dm755 "$BUILD_SRC/settings/typhon_island_settings.py" "$ROOTFS/usr/share/typhon/airdrop-byhand/typhon_island_settings.py"
ISLE_SRC="${ISLE_SRC:-$BUILD_SRC/../isle-airshare}"
if [ -d "$ISLE_SRC" ]; then
  cp "$ISLE_SRC/airdrop-cam.py" \
     "$ISLE_SRC/hand_landmarker.task" \
     "$ROOTFS/usr/share/typhon/airdrop-byhand/"
fi
cat > "$ROOTFS/usr/share/applications/typhon-island-settings.desktop" <<'EOF'
[Desktop Entry]
Version=1.0
Type=Application
Name=Dynamic Island & AirDrop ByHand
Comment=Cài đặt Dynamic Island và chia sẻ không chạm AirDrop ByHand
Exec=python3 /usr/share/typhon/airdrop-byhand/typhon_island_settings.py
Icon=/usr/share/icons/hicolor/512x512/apps/typhon-logo.png
Terminal=false
Categories=Settings;System;
StartupWMClass=org.typhon.IslandSettings
EOF

# Pre-installed Facebook WebApp (with official macOS-squircle icon)
install -Dm644 "$BUILD_SRC/app-center/icons/facebook.png" "$ROOTFS/usr/share/typhon/center/icons/facebook.png"
cat > "$ROOTFS/usr/share/applications/typhon-facebook.desktop" <<'EOF'
[Desktop Entry]
Version=1.0
Type=Application
Name=Facebook
Comment=Facebook chạy độc lập tích hợp chặn quảng cáo
Exec=google-chrome-stable --app=https://www.facebook.com --class=TyphonFacebook
Icon=/usr/share/typhon/center/icons/facebook.png
Terminal=false
Categories=Network;
StartupWMClass=TyphonFacebook
EOF

# Rename macos power services cleanly to typhon inside chroot
if [ -f "$ROOTFS/etc/systemd/system/macos-hw-power-boot.service" ]; then
  mv "$ROOTFS/etc/systemd/system/macos-hw-power-boot.service" "$ROOTFS/etc/systemd/system/typhon-power-boot.service"
fi
if [ -f "$ROOTFS/etc/systemd/system/ubuntu-macos-sleep-wakeups.service" ]; then
  mv "$ROOTFS/etc/systemd/system/ubuntu-macos-sleep-wakeups.service" "$ROOTFS/etc/systemd/system/typhon-sleep-wakeups.service"
fi

# System-wide default GNOME schema override (wallpaper, dark theme, dock favorites)
install -Dm644 "$BUILD_SRC/configs/99-typhon-defaults.gschema.override" \
  "$ROOTFS/usr/share/glib-2.0/schemas/99-typhon-defaults.gschema.override"

# Default user skeleton: auto-enable AirDrop ByHand user service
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

echo "=== [4/7] Chroot: Gỡ toàn bộ app bảo mật & chỉnh sửa chuyên nghiệp, cập nhật Plymouth & initramfs ==="
mount --bind /dev "$ROOTFS/dev"
mount --bind /dev/pts "$ROOTFS/dev/pts"
mount -t proc proc "$ROOTFS/proc"
mount -t sysfs sysfs "$ROOTFS/sys"
cleanup_mounts() {
  umount -lf "$ROOTFS/dev/pts" 2>/dev/null || true
  umount -lf "$ROOTFS/dev" 2>/dev/null || true
  umount -lf "$ROOTFS/proc" 2>/dev/null || true
  umount -lf "$ROOTFS/sys" 2>/dev/null || true
}
trap cleanup_mounts EXIT

chroot "$ROOTFS" /bin/bash -e <<'CHROOT_EOF'
export DEBIAN_FRONTEND=noninteractive
# Remove security/pentest tools and pro photo/video editors (keep default image/video viewers!)
PURGE_LIST=(
  aircrack-ng bettercap bettercap-caplets bettercap-ui gobuster
  hashcat hashcat-data hydra john john-data nikto nmap nmap-common
  sqlmap tcpdump tshark wireshark wireshark-common veracrypt
  gimp kdenlive blender inkscape audacity darktable rawtherapee krita shotcut openshot obs-studio
)
TO_REMOVE=()
for p in "${PURGE_LIST[@]}"; do
  if dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q "install ok installed"; then
    TO_REMOVE+=("$p")
  fi
done
if [ "${#TO_REMOVE[@]}" -gt 0 ]; then
  apt-get purge -y "${TO_REMOVE[@]}" || true
fi
apt-get autoremove -y || true
apt-get clean

# Compile GNOME gsettings overrides
glib-compile-schemas /usr/share/glib-2.0/schemas/ || true

# Activate Typhon Plymouth boot animation as default
update-alternatives --install /usr/share/plymouth/themes/default.plymouth default.plymouth \
  /usr/share/plymouth/themes/typhon-boot/typhon-boot.plymouth 200
update-alternatives --set default.plymouth \
  /usr/share/plymouth/themes/typhon-boot/typhon-boot.plymouth

# Every install must get its own SSH host keys, not the build machine's.
rm -f /etc/ssh/ssh_host_*
cat > /etc/systemd/system/typhon-ssh-hostkeys.service <<'UNIT'
[Unit]
Description=Generate SSH host keys on first boot
Before=ssh.service ssh.socket
ConditionPathExists=!/etc/ssh/ssh_host_ed25519_key

[Service]
Type=oneshot
ExecStart=/usr/bin/ssh-keygen -A

[Install]
WantedBy=multi-user.target
UNIT
mkdir -p /etc/systemd/system/multi-user.target.wants
ln -sf ../typhon-ssh-hostkeys.service /etc/systemd/system/multi-user.target.wants/typhon-ssh-hostkeys.service
# The live-session sudo rule must not reach installed systems (casper adds its own at live boot).
rm -f /etc/sudoers.d/typhon-live
# Snap mount units from the build machine, without their .snap files, fail at every boot.
rm -f /etc/systemd/system/snap-*.mount /etc/systemd/system/*.wants/snap-*.mount
rm -f /etc/apt/sources.list.d/*.curtin.orig

# Clean machine-id & personal logs for release
truncate -s 0 /etc/machine-id
rm -f /var/lib/dbus/machine-id
rm -rf /var/log/journal/* /tmp/*

# Regenerate initramfs with casper & typhon-boot Plymouth theme
update-initramfs -u -k all
CHROOT_EOF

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

cp "$KERNEL" "$ISO_DIR/casper/vmlinuz"
cp "$INITRD" "$ISO_DIR/casper/initrd"

mksquashfs "$ROOTFS" "$ISO_DIR/casper/filesystem.squashfs" \
  -comp zstd -Xcompression-level 12 -b 1M -noappend -processors "$(nproc)"
printf "%s" "$(du -sx --block-size=1 "$ROOTFS" | cut -f1)" > "$ISO_DIR/casper/filesystem.size"

cat > "$ISO_DIR/boot/grub/grub.cfg" <<'EOF'
set timeout=3
set default=0

menuentry "Khởi động Typhon 1.0.0" {
    linux /casper/vmlinuz boot=casper quiet splash ---
    initrd /casper/initrd
}

menuentry "Typhon 1.0.0 (Chế độ đồ họa an toàn)" {
    linux /casper/vmlinuz boot=casper nomodeset quiet splash ---
    initrd /casper/initrd
}
EOF

echo "=== [6/7] Tạo file ISO boot UEFI + BIOS ($ISO_NAME) ==="
grub-mkrescue -o "$OUT_DIR/$ISO_NAME" "$ISO_DIR" -- -volid "TYPHON_1_0_0"

echo "=== [7/7] Tạo SHA256SUMS & Ký số GPG bản phát hành Typhon 1.0.0 ==="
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
echo "=== HOÀN TẤT ĐÓNG GÓI & KÝ SỐ TYPHON 1.0.0 ==="
