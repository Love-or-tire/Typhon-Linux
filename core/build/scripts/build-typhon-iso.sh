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

echo "=== [3/7] Nạp nhận diện Typhon $TYPHON_VERSION, Plymouth Boot, Typhon Center, TyHelp (cố định), AirDrop ByHand ==="
# Branding & OS identity
install -Dm644 "$BUILD_SRC/configs/os-release" "$ROOTFS/etc/os-release"
install -Dm644 "$BUILD_SRC/configs/os-release" "$ROOTFS/usr/lib/os-release"
sed -i "s/^\(PRETTY_NAME=\"Typhon \|VERSION_ID=\"\|VERSION=\"\)[0-9.]*/\1$TYPHON_VERSION/" \
  "$ROOTFS/etc/os-release" "$ROOTFS/usr/lib/os-release"
echo "typhon" > "$ROOTFS/etc/hostname"
# Everything the user reads says Typhon: login banner, lsb_release, the GRUB menu.
printf 'Typhon %s \\n \\l\n\n' "$TYPHON_VERSION" > "$ROOTFS/etc/issue"
printf 'Typhon %s\n' "$TYPHON_VERSION" > "$ROOTFS/etc/issue.net"
cat > "$ROOTFS/etc/lsb-release" <<EOF
DISTRIB_ID=Typhon
DISTRIB_RELEASE=$TYPHON_VERSION
DISTRIB_CODENAME=stonking
DISTRIB_DESCRIPTION="Typhon $TYPHON_VERSION"
EOF
if [ -f "$ROOTFS/etc/default/grub" ]; then
  sed -i 's/^GRUB_DISTRIBUTOR=.*/GRUB_DISTRIBUTOR="Typhon"/' "$ROOTFS/etc/default/grub"
  # Installed Typhon lists every OS on the PC (Windows, other Linux) in its boot menu,
  # and always shows the menu so the user can switch.
  sed -i '/^#\?GRUB_DISABLE_OS_PROBER=/d; /^GRUB_TIMEOUT_STYLE=/d; /^GRUB_TIMEOUT=/d' "$ROOTFS/etc/default/grub"
  printf 'GRUB_DISABLE_OS_PROBER=false\nGRUB_TIMEOUT_STYLE=menu\nGRUB_TIMEOUT=5\n' >> "$ROOTFS/etc/default/grub"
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

# Pseudo filesystems for the chroot. Mounted here already because installing the typhon-desktop
# package below runs its maintainer scripts inside the chroot.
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

ext_uuid() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["uuid"])' "$1/metadata.json" 2>/dev/null; }
SYS_EXT="$ROOTFS/usr/local/share/gnome-shell/extensions"
PKG_EXT="$ROOTFS/usr/share/gnome-shell/extensions"
OVERRIDE="$BUILD_SRC/configs/99-typhon-defaults.gschema.override"
ENABLED_EXT=" $(sed -n "s/^enabled-extensions=\[\(.*\)\]\$/\1/p" "$OVERRIDE" | head -n 1 | tr -d "' " | tr ',' ' ') "
TYPHON_DESKTOP_DEB="${TYPHON_DESKTOP_DEB:-}"

if [ -n "$TYPHON_DESKTOP_DEB" ]; then
  # The typhon-desktop package (core/packaging/typhon-desktop) carries the extensions, themes,
  # schema override, session daemons and systemd user units, all owned by dpkg.
  [ -f "$TYPHON_DESKTOP_DEB" ] || { echo "LỖI: không thấy gói TYPHON_DESKTOP_DEB=$TYPHON_DESKTOP_DEB" >&2; exit 1; }
  echo "Cài gói giao diện: $TYPHON_DESKTOP_DEB"
  cp "$TYPHON_DESKTOP_DEB" "$ROOTFS/tmp/typhon-desktop.deb"
  # dpkg -i fails only on missing dependencies; apt-get -f then pulls them and configures the package.
  chroot "$ROOTFS" dpkg -i /tmp/typhon-desktop.deb || \
    chroot "$ROOTFS" env DEBIAN_FRONTEND=noninteractive apt-get install -f -y --no-install-recommends
  rm -f "$ROOTFS/tmp/typhon-desktop.deb"
  chroot "$ROOTFS" dpkg-query -W -f='${Status}\n' typhon-desktop | grep -q "install ok installed" || \
    { echo "LỖI: gói typhon-desktop chưa cài xong" >&2; exit 1; }
  # GNOME searches /usr/local/share before /usr/share, so a stale copy the host left there would
  # hide the packaged extension.
  for uuid in $ENABLED_EXT; do
    if [ -d "$SYS_EXT/$uuid" ]; then
      echo "Bỏ bản cũ $SYS_EXT/$uuid (gói typhon-desktop đã có extension này)"
      rm -r "${SYS_EXT:?}/${uuid:?}"
    fi
  done
  # The package enables airdrop-byhand.service for every user through
  # /etc/systemd/user/graphical-session.target.wants. Drop the host skeleton's own copies so the
  # unit is not started twice from default.target and the packaged one under /usr is used.
  rm -f "$ROOTFS/etc/skel/.config/systemd/user/airdrop-byhand.service" \
        "$ROOTFS/etc/skel/.config/systemd/user/default.target.wants/airdrop-byhand.service" \
        "$ROOTFS/etc/skel/.config/systemd/user/graphical-session.target.wants/airdrop-byhand.service"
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

# TyphonCore used G_RESOURCE_OVERLAYS to swap GNOME Shell's whole main.js. With the modules
# installed as real extensions it would load them a second time, and after any gnome-shell
# upgrade the stale main.js can keep the shell from starting. Remove it.
rm -f "$ROOTFS/etc/environment.d/90-typhon-core.conf"       "$ROOTFS/etc/systemd/user/org.gnome.Shell@.service.d/typhon.conf"       "$ROOTFS/etc/systemd/user/org.gnome.Shell@wayland.service.d/typhon.conf"
rm -rf "$ROOTFS/usr/share/typhon/shell-overlay"
# ydotoold needs /dev/uinput, which a normal user cannot open: it crash-looped at every login.
rm -f "$ROOTFS/etc/systemd/user/default.target.wants/ydotool.service"
# Let the Light/Dark switch in Settings decide; skel forced GTK3 apps dark forever.
sed -i '/^gtk-application-prefer-dark-theme=/d' "$ROOTFS/etc/skel/.config/gtk-3.0/settings.ini"     "$ROOTFS/etc/skel/.config/gtk-4.0/settings.ini" 2>/dev/null || true

# Every dock favorite must be an app the image really has, or the dock comes up short.
MISSING=()
for app in $(sed -n "s/^favorite-apps=\[\(.*\)\]\$/\1/p" "$OVERRIDE" | head -n 1 | tr -d "' " | tr ',' ' '); do
  found=
  for d in usr/share/applications usr/local/share/applications var/lib/flatpak/exports/share/applications; do
    [ -f "$ROOTFS/$d/$app" ] && found=1
  done
  [ -n "$found" ] || MISSING+=("$app")
done
if [ "${#MISSING[@]}" -gt 0 ]; then
  echo "LỖI: app trong dock không có trong image: ${MISSING[*]}" >&2
  exit 1
fi
for uuid in $ENABLED_EXT; do
  [ -f "$SYS_EXT/$uuid/metadata.json" ] || [ -f "$PKG_EXT/$uuid/metadata.json" ] || { echo "LỖI: extension $uuid chưa có trong image" >&2; exit 1; }
done

# Without the package: default user skeleton auto-enables the AirDrop ByHand user service (1.0.0).
if [ -z "$TYPHON_DESKTOP_DEB" ]; then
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

# Icon theme: WhiteSur from upstream source, never the builder's /usr/share/icons/WhiteSur-macOS
# (1.0.0 shipped that: PNG app logos of third parties and um-* icons from the builder's apps, see
# core/desktop/LICENSES.md). Pinned to a commit and checked by SHA-256; GitHub keeps commit
# archives byte-stable. The Debian package cannot do this, since a package build must not download.
# install.sh makes WhiteSur, WhiteSur-light and WhiteSur-dark (the default macOS style, Apple
# logo); icon-theme in 99-typhon-defaults.gschema.override must name one of them.
WHITESUR_ICONS_COMMIT="${WHITESUR_ICONS_COMMIT:-73d8040da51a9ed74e47c7366e7e9ff437601a5c}" # tag 2026-09-10
WHITESUR_ICONS_SHA256="${WHITESUR_ICONS_SHA256:-96661649071d8a9664b40d42abea75286175234473106156e9a4b25f54e6cb0c}"
ICON_THEME="$(sed -n "s/^icon-theme='\(.*\)'\$/\1/p" "$OVERRIDE" | head -n 1)"
case "$ICON_THEME" in
  WhiteSur|WhiteSur-light|WhiteSur-dark) ;;
  *) echo "LỖI: icon-theme='$ICON_THEME' trong $OVERRIDE không phải tên install.sh của WhiteSur tạo ra" >&2; exit 1 ;;
esac
command -v curl >/dev/null || apt-get install -y --no-install-recommends curl ca-certificates
command -v gtk-update-icon-cache >/dev/null || apt-get install -y --no-install-recommends gtk-update-icon-cache
ICONS_TMP="${WORK_DIR:?}/whitesur-icons"
rm -rf "$ICONS_TMP"
mkdir -p "$ICONS_TMP"
curl -fsSL --retry 3 -o "$ICONS_TMP/src.tar.gz" \
  "https://github.com/vinceliuice/WhiteSur-icon-theme/archive/$WHITESUR_ICONS_COMMIT.tar.gz"
echo "$WHITESUR_ICONS_SHA256  $ICONS_TMP/src.tar.gz" | sha256sum -c - || \
  { echo "LỖI: SHA-256 của WhiteSur-icon-theme không khớp" >&2; exit 1; }
tar -xzf "$ICONS_TMP/src.tar.gz" -C "$ICONS_TMP" --strip-components=1
ICONS_DIR="${ROOTFS:?}/usr/share/icons"
rm -rf "$ICONS_DIR/WhiteSur-macOS" "$ICONS_DIR/WhiteSur" "$ICONS_DIR/WhiteSur-light" "$ICONS_DIR/WhiteSur-dark"
bash "$ICONS_TMP/install.sh" -d "$ICONS_DIR"
install -Dm644 "$ICONS_TMP/COPYING" "$ROOTFS/usr/share/doc/whitesur-icon-theme/copyright"
rm -rf "$ICONS_TMP"
[ -f "$ICONS_DIR/$ICON_THEME/index.theme" ] || { echo "LỖI: install.sh không tạo $ICON_THEME" >&2; exit 1; }
# dconf defaults copied from the host win over the schema override; point them at the new theme.
for f in "$ROOTFS"/etc/dconf/db/local.d/*; do
  if [ -f "$f" ]; then sed -i "s/^icon-theme=.*/icon-theme='$ICON_THEME'/" "$f"; fi
done
echo "Icon theme: $ICON_THEME (WhiteSur-icon-theme $WHITESUR_ICONS_COMMIT)"

echo "=== [4/7] Chroot: Gỡ toàn bộ app bảo mật & chỉnh sửa chuyên nghiệp, cập nhật Plymouth & initramfs ==="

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

# Compile GNOME gsettings overrides. A failure here silently drops the Typhon defaults
# (dock favorites, theme, extensions), so it must stop the build.
glib-compile-schemas /usr/share/glib-2.0/schemas/
if command -v dconf >/dev/null && [ -d /etc/dconf/db/local.d ]; then
  dconf update
fi

# The build machine's own accounts (1.0.0 shipped "typhon", uid 1002, with no home) must not
# ship. casper's adduser skips a user that already exists, so the live user never got a home
# from /etc/skel: no Desktop, no GTK theme files, no per-user services.
for u in $(awk -F: '$3 >= 1000 && $3 < 60000 {print $1}' /etc/passwd); do
  userdel -f "$u" || true
done
rm -f /var/lib/AccountsService/users/* /var/lib/AccountsService/icons/*
# casper's 15autologin only fills in the commented defaults; installs must not log in a deleted user.
if [ -f /etc/gdm3/custom.conf ]; then
  sed -i -E 's/^AutomaticLoginEnable *=.*/#  AutomaticLoginEnable = true/; s/^AutomaticLogin *=.*/#  AutomaticLogin = user1/' /etc/gdm3/custom.conf
fi

# The live session runs from a RAM overlay. Indexers, updaters, telemetry, tuning made for the
# build laptop and VPN/VM daemons only slow it down, so they wait until Typhon is installed.
LIVE_OFF_SYSTEM=(
  kdump-tools.service grub-initrd-fallback.service apport.service
  tyhelp-telemetry.timer typhon-adshield-update.timer
  apt-daily.timer apt-daily-upgrade.timer unattended-upgrades.service fwupd-refresh.timer
  man-db.timer update-notifier-download.timer update-notifier-motd.timer motd-news.timer ua-timer.timer
  anacron.service anacron.timer dpkg-db-backup.timer sysstat.service
  tor.service openvpn.service qemu-kvm.service
  typhon-power-boot.service typhon-sleep-wakeups.service dell-ac-bypass-charge.service typhon-share-ble.service
)
LIVE_OFF_USER=(localsearch-3.service ubuntu-insights-collect.timer ubuntu-insights-upload.timer)
live_off() {
  mkdir -p "$1/$2.d"
  printf '[Unit]\n# Typhon live session: start only on an installed system.\nConditionKernelCommandLine=!boot=casper\n' \
    > "$1/$2.d/typhon-live.conf"
}
for u in "${LIVE_OFF_SYSTEM[@]}"; do live_off /etc/systemd/system "$u"; done
for u in "${LIVE_OFF_USER[@]}"; do live_off /etc/systemd/user "$u"; done

# sssd with no sssd.conf only fails, with its sockets, at every boot.
if [ ! -f /etc/sssd/sssd.conf ]; then
  systemctl disable sssd.service 2>/dev/null || true
  rm -rf /etc/systemd/system/sssd.service.wants
  rm -f /etc/systemd/system/multi-user.target.wants/sssd.service
fi
# Units that start snaps (/snap is not shipped) fail at every boot and every login.
rm -f /etc/systemd/system/snap.* /etc/systemd/system/*.wants/snap.* \
      /etc/systemd/user/snap.* /etc/systemd/user/*.wants/snap.*

# Plymouth must never hold the screen forever: if nothing has taken it over 120 s after the
# animation started (GDM failed, a unit hangs), close it so the text console shows why.
cat > /etc/systemd/system/typhon-plymouth-watchdog.service <<'UNIT'
[Unit]
Description=Close the boot animation if the desktop has not taken over the screen
DefaultDependencies=no
After=plymouth-start.service
# Stop with the boot it watches, so it never closes the shutdown splash.
Conflicts=shutdown.target
Before=shutdown.target
ConditionPathExists=/usr/bin/plymouth

[Service]
Type=simple
ExecStart=/bin/sh -c 'sleep 120; if /usr/bin/plymouth --ping; then /usr/bin/plymouth quit; fi'

[Install]
WantedBy=sysinit.target
UNIT
mkdir -p /etc/systemd/system/sysinit.target.wants
ln -sf ../typhon-plymouth-watchdog.service /etc/systemd/system/sysinit.target.wants/typhon-plymouth-watchdog.service
# The finale only plays an animation before GDM; never let it delay the login screen for long.
mkdir -p /etc/systemd/system/typhon-boot-finale.service.d /etc/systemd/system/plymouth-quit-wait.service.d
printf '[Service]\nTimeoutStartSec=10s\n' > /etc/systemd/system/typhon-boot-finale.service.d/timeout.conf
printf '[Service]\nTimeoutStartSec=60s\n' > /etc/systemd/system/plymouth-quit-wait.service.d/timeout.conf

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

# With Secure Boot on, firmware trusts only Microsoft-signed shim -> Canonical-signed GRUB ->
# a kernel signed by Canonical or an enrolled MOK. A fresh PC has no Typhon MOK yet, so the
# live ISO boots Ubuntu's signed generic kernel when one is installed; the installed system
# keeps the MOK-signed Typhon kernel above.
LIVE_KERNEL="$KERNEL"; LIVE_INITRD="$INITRD"
if [ "${TYPHON_SECUREBOOT:-0}" = 1 ]; then
  GENERIC=$(ls -1 "$ROOTFS"/boot/vmlinuz-*-generic 2>/dev/null | sort -V | tail -n 1 || true)
  if [ -n "$GENERIC" ] && [ -f "$ROOTFS/boot/initrd.img-${GENERIC##*/vmlinuz-}" ]; then
    LIVE_KERNEL="$GENERIC"; LIVE_INITRD="$ROOTFS/boot/initrd.img-${GENERIC##*/vmlinuz-}"
  else
    echo "CẢNH BÁO: không có kernel generic đã ký; ISO chỉ boot Secure Boot khi đã enroll typhon-mok.der" >&2
  fi
fi
cp "$LIVE_KERNEL" "$ISO_DIR/casper/vmlinuz"
cp "$LIVE_INITRD" "$ISO_DIR/casper/initrd"

# Signed GRUB finds the ISO by this file; the 1.0.0 ISO had it, the script did not.
mkdir -p "$ISO_DIR/.disk"
echo "Typhon $TYPHON_VERSION amd64" > "$ISO_DIR/.disk/info"

mksquashfs "$ROOTFS" "$ISO_DIR/casper/filesystem.squashfs" \
  -comp zstd -Xcompression-level 12 -b 1M -noappend -processors "$(nproc)"
printf "%s" "$(du -sx --block-size=1 "$ROOTFS" | cut -f1)" > "$ISO_DIR/casper/filesystem.size"

cat > "$ISO_DIR/boot/grub/grub.cfg" <<'EOF'
insmod all_video
set gfxpayload=keep
search --no-floppy --set=root --file /.disk/info
set timeout=3
set default=0

menuentry "Khởi động Typhon @TYPHON_VERSION@" {
    linux /casper/vmlinuz boot=casper quiet splash ---
    initrd /casper/initrd
}

menuentry "Typhon @TYPHON_VERSION@ (Chế độ đồ họa an toàn)" {
    linux /casper/vmlinuz boot=casper nomodeset quiet plymouth.enable=0 ---
    initrd /casper/initrd
}

# No boot animation, every boot message on screen: use this when boot hangs on the logo.
menuentry "Typhon @TYPHON_VERSION@ (Chẩn đoán khởi động, hiện log)" {
    linux /casper/vmlinuz boot=casper plymouth.enable=0 systemd.show_status=1 ---
    initrd /casper/initrd
}

menuentry "Typhon @TYPHON_VERSION@ - TyHelp Recovery Console (Root Repair)" {
    linux /casper/vmlinuz boot=casper systemd.unit=rescue.target ---
    initrd /casper/initrd
}

# Other systems on this PC: each entry appears only if its boot loader is found.
if [ "$grub_platform" = "efi" ]; then
  insmod part_gpt
  insmod fat
  insmod chain
  if search --no-floppy --set=winroot --file /EFI/Microsoft/Boot/bootmgfw.efi; then
    menuentry "Windows Boot Manager" {
      search --no-floppy --set=root --file /EFI/Microsoft/Boot/bootmgfw.efi
      chainloader /EFI/Microsoft/Boot/bootmgfw.efi
    }
  fi
  if search --no-floppy --set=lnxroot --file /EFI/ubuntu/shimx64.efi; then
    menuentry "Typhon / Linux installed on this PC" {
      search --no-floppy --set=root --file /EFI/ubuntu/shimx64.efi
      chainloader /EFI/ubuntu/shimx64.efi
    }
  fi
  menuentry "UEFI Firmware Settings (BIOS)" {
    fwsetup
  }
fi

menuentry "Restart" {
    reboot
}

menuentry "Power off" {
    halt
}
EOF
sed -i "s/@TYPHON_VERSION@/$TYPHON_VERSION/g" "$ISO_DIR/boot/grub/grub.cfg"

echo "=== [6/7] Tạo file ISO boot UEFI + BIOS ($ISO_NAME) ==="
if [ "${TYPHON_SECUREBOOT:-0}" != 1 ]; then
  grub-mkrescue -o "$OUT_DIR/$ISO_NAME" "$ISO_DIR" -- -volid "$VOLID"
else
  # Secure Boot ISO: shim (Microsoft-signed) + Canonical-signed GRUB in the EFI image,
  # GRUB BIOS core for legacy boot, hybrid so it also works written to a USB stick.
  apt-get install -y --no-install-recommends shim-signed grub-efi-amd64-signed grub-pc-bin dosfstools mtools xorriso
  pick() { for f in "$@"; do [ -f "$f" ] && { echo "$f"; return; }; done; echo "Thiếu: $*" >&2; exit 1; }
  SHIM=$(pick /usr/lib/shim/shimx64.efi.signed.latest /usr/lib/shim/shimx64.efi.signed)
  MOKMGR=$(pick /usr/lib/shim/mmx64.efi.signed /usr/lib/shim/mmx64.efi)
  SGRUB=$(pick /usr/lib/grub/x86_64-efi-signed/gcdx64.efi.signed)

  EFI_IMG="$WORK_DIR/efiboot.img"
  rm -f "$EFI_IMG"
  mkfs.vfat -C "$EFI_IMG" 10240 >/dev/null
  mmd -i "$EFI_IMG" ::/EFI ::/EFI/BOOT ::/EFI/ubuntu
  mcopy -i "$EFI_IMG" "$SHIM" ::/EFI/BOOT/BOOTX64.EFI
  mcopy -i "$EFI_IMG" "$SGRUB" ::/EFI/BOOT/grubx64.efi
  mcopy -i "$EFI_IMG" "$MOKMGR" ::/EFI/BOOT/mmx64.efi
  # Fallback in case the signed GRUB looks under /EFI/ubuntu for its first config.
  printf 'search --no-floppy --set=root --file /.disk/info\nset prefix=($root)/boot/grub\nconfigfile $prefix/grub.cfg\n' > "$WORK_DIR/efi-grub.cfg"
  mcopy -i "$EFI_IMG" "$WORK_DIR/efi-grub.cfg" ::/EFI/ubuntu/grub.cfg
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
