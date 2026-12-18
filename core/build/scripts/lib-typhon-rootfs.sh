#!/usr/bin/env bash
# Shared steps for the Typhon live root filesystem, sourced by build-typhon-iso.sh (copy of the
# running system) and typhon-build.sh (debootstrap from a package list). Not run on its own.
# The caller sets: BUILD_SRC (core/build), ROOTFS, ISO_DIR, WORK_DIR, TYPHON_VERSION.

# typhon_divert <file>: package updates leave the Typhon version of a packaged file alone.
typhon_divert() {
  chroot "$ROOTFS" dpkg-divert --local --rename --divert "$1.distrib" --add "$1"
}

# Branding and OS identity: os-release, hostname, issue, lsb-release, GRUB defaults, motd.
typhon_rootfs_identity() {
  # base-files owns os-release and would put Debian's name back with its next update.
  typhon_divert /usr/lib/os-release
  install -Dm644 "$BUILD_SRC/configs/os-release" "$ROOTFS/usr/lib/os-release"
  sed -i "s/^\(PRETTY_NAME=\"Typhon \|VERSION_ID=\"\|VERSION=\"\)[0-9.]*/\1$TYPHON_VERSION/" \
    "$ROOTFS/usr/lib/os-release"
  ln -sf ../usr/lib/os-release "$ROOTFS/etc/os-release"
  echo "typhon" > "$ROOTFS/etc/hostname"
  # Everything the user reads says Typhon: login banner, lsb_release, the GRUB menu.
  printf 'Typhon %s \\n \\l\n\n' "$TYPHON_VERSION" > "$ROOTFS/etc/issue"
  printf 'Typhon %s\n' "$TYPHON_VERSION" > "$ROOTFS/etc/issue.net"
  cat > "$ROOTFS/etc/lsb-release" <<EOF
DISTRIB_ID=Typhon
DISTRIB_RELEASE=$TYPHON_VERSION
DISTRIB_CODENAME=$(sed -n 's/^VERSION_CODENAME=//p' "$BUILD_SRC/configs/os-release")
DISTRIB_DESCRIPTION="Typhon $TYPHON_VERSION"
EOF
  if [ -f "$ROOTFS/etc/default/grub" ]; then
    sed -i 's/^GRUB_DISTRIBUTOR=.*/GRUB_DISTRIBUTOR="Typhon"/' "$ROOTFS/etc/default/grub"
    # Installed Typhon lists every OS on the PC (Windows, other Linux) in its boot menu,
    # and always shows the menu so the user can switch.
    sed -i '/^#\?GRUB_DISABLE_OS_PROBER=/d; /^GRUB_TIMEOUT_STYLE=/d; /^GRUB_TIMEOUT=/d' "$ROOTFS/etc/default/grub"
    printf 'GRUB_DISABLE_OS_PROBER=false\nGRUB_TIMEOUT_STYLE=menu\nGRUB_TIMEOUT=5\n' >> "$ROOTFS/etc/default/grub"
  fi
  # No message of the day: the stock one introduces another distribution.
  : > "$ROOTFS/etc/motd"
  rm -f "$ROOTFS/etc/update-motd.d/10-uname"
}

# Typhon's logo where GDM, Plymouth and the apps show the distribution's, and no Debian wallpapers
# in Settings. GNOME Settings depends on desktop-base, so that package stays. The chroot needs
# python3-pil. Package updates keep all of this.
typhon_vendor_art() {
  local logo=/usr/share/icons/hicolor/512x512/apps/typhon-logo.png f
  if [ ! -f "$ROOTFS$logo" ]; then
    echo "CẢNH BÁO: thiếu logo Typhon, màn hình đăng nhập giữ logo Debian" >&2
    return 0
  fi
  typhon_divert /usr/share/plymouth/debian-logo.png
  for f in "$ROOTFS"/usr/share/gnome-background-properties/debian-*.xml; do
    if [ -f "$f" ]; then typhon_divert "${f#"$ROOTFS"}"; fi
  done
  chroot "$ROOTFS" python3 - "$logo" <<'PY_EOF'
import base64, sys
from pathlib import Path
from PIL import Image

source = Path(sys.argv[1])
logo = Image.open(source).convert("RGBA")
out = Path("/usr/share/typhon/vendor-logos")
out.mkdir(parents=True, exist_ok=True)
svg = (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><image width="512" height="512" '
    f'href="data:image/png;base64,{base64.b64encode(source.read_bytes()).decode()}"/></svg>\n'
)
# The names desktop-base uses.
for name in ("logo", "logo-text", "logo-text-version"):
    for size in (64, 128, 256):
        logo.resize((size, size), Image.LANCZOS).save(out / f"{name}-{size}.png")
    (out / f"{name}.svg").write_text(svg)
logo.resize((128, 128), Image.LANCZOS).save("/usr/share/plymouth/debian-logo.png")
PY_EOF
  chroot "$ROOTFS" update-alternatives --install /usr/share/images/vendor-logos vendor-logos \
    /usr/share/typhon/vendor-logos 100
  chroot "$ROOTFS" update-alternatives --set vendor-logos /usr/share/typhon/vendor-logos
}

# Menu entries for the Typhon apps (files installed by the caller or by typhon-desktop).
typhon_desktop_entries() {
mkdir -p "$ROOTFS/usr/share/applications"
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
}

# Pseudo filesystems for the chroot (package maintainer scripts run inside it).
typhon_chroot_mount() {
  mkdir -p "$ROOTFS/dev" "$ROOTFS/proc" "$ROOTFS/sys"
  mount --bind /dev "$ROOTFS/dev"
  mount --bind /dev/pts "$ROOTFS/dev/pts"
  mount -t proc proc "$ROOTFS/proc"
  mount -t sysfs sysfs "$ROOTFS/sys"
}
cleanup_mounts() {
  umount -lf "$ROOTFS/dev/pts" 2>/dev/null || true
  umount -lf "$ROOTFS/dev" 2>/dev/null || true
  umount -lf "$ROOTFS/proc" 2>/dev/null || true
  umount -lf "$ROOTFS/sys" 2>/dev/null || true
}

# Extension lists read from the schema override. Sets SYS_EXT, PKG_EXT, OVERRIDE, ENABLED_EXT.
ext_uuid() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["uuid"])' "$1/metadata.json" 2>/dev/null; }
typhon_ext_vars() {
  SYS_EXT="$ROOTFS/usr/local/share/gnome-shell/extensions"
  PKG_EXT="$ROOTFS/usr/share/gnome-shell/extensions"
  OVERRIDE="$BUILD_SRC/configs/99-typhon-defaults.gschema.override"
  ENABLED_EXT=" $(sed -n "s/^enabled-extensions=\[\(.*\)\]\$/\1/p" "$OVERRIDE" | head -n 1 | tr -d "' " | tr ',' ' ') "
}

# Installs the typhon-desktop package ($1) into the chroot. The chroot must be mounted.
typhon_install_desktop_deb() {
  local TYPHON_DESKTOP_DEB="$1"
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
}

# Old overlays and settings that break the shell or the live session.
typhon_rootfs_desktop_cleanup() {
  # TyphonCore used G_RESOURCE_OVERLAYS to swap GNOME Shell's whole main.js. With the modules
  # installed as real extensions it would load them a second time, and after any gnome-shell
  # upgrade the stale main.js can keep the shell from starting. Remove it.
  rm -f "$ROOTFS/etc/environment.d/90-typhon-core.conf"       "$ROOTFS/etc/systemd/user/org.gnome.Shell@.service.d/typhon.conf"       "$ROOTFS/etc/systemd/user/org.gnome.Shell@wayland.service.d/typhon.conf"
  rm -rf "$ROOTFS/usr/share/typhon/shell-overlay"
  # ydotoold needs /dev/uinput, which a normal user cannot open: it crash-looped at every login.
  rm -f "$ROOTFS/etc/systemd/user/default.target.wants/ydotool.service"
  # Let the Light/Dark switch in Settings decide; skel forced GTK3 apps dark forever.
  sed -i '/^gtk-application-prefer-dark-theme=/d' "$ROOTFS/etc/skel/.config/gtk-3.0/settings.ini"     "$ROOTFS/etc/skel/.config/gtk-4.0/settings.ini" 2>/dev/null || true
}

# Every dock favorite must be an app the image really has, and every enabled extension must be
# installed. With $1 = warn, a missing dock app is only reported (CI image without Chrome).
typhon_check_image() {
  local mode="${1:-strict}" app found d uuid
  MISSING=()
  for app in $(sed -n "s/^favorite-apps=\[\(.*\)\]\$/\1/p" "$OVERRIDE" | head -n 1 | tr -d "' " | tr ',' ' '); do
    found=
    for d in usr/share/applications usr/local/share/applications var/lib/flatpak/exports/share/applications; do
      [ -f "$ROOTFS/$d/$app" ] && found=1
    done
    [ -n "$found" ] || MISSING+=("$app")
  done
  if [ "${#MISSING[@]}" -gt 0 ]; then
    if [ "$mode" = warn ]; then
      echo "CẢNH BÁO: app trong dock không có trong image: ${MISSING[*]}" >&2
    else
      echo "LỖI: app trong dock không có trong image: ${MISSING[*]}" >&2
      exit 1
    fi
  fi
  for uuid in $ENABLED_EXT; do
    [ -f "$SYS_EXT/$uuid/metadata.json" ] || [ -f "$PKG_EXT/$uuid/metadata.json" ] || { echo "LỖI: extension $uuid chưa có trong image" >&2; exit 1; }
  done
}

# Icon theme: WhiteSur from upstream source, never the builder's /usr/share/icons/WhiteSur-macOS
typhon_whitesur_icons() {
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
}

# Inside the chroot: purge tools that do not ship, compile schemas, drop build accounts, keep
# slow services off in the live session, Plymouth watchdog, SSH host keys, machine-id, initramfs.
# The chroot must be mounted.
typhon_live_hygiene() {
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
# ship. live-config skips a user that already exists, so the live user would get no home
# from /etc/skel: no Desktop, no GTK theme files, no per-user services.
for u in $(awk -F: '$3 >= 1000 && $3 < 60000 {print $1}' /etc/passwd); do
  userdel -f "$u" || true
done
rm -f /var/lib/AccountsService/users/* /var/lib/AccountsService/icons/*
# live-config turns autologin on in the live session; installs must not log in a deleted user.
if [ -f /etc/gdm3/daemon.conf ]; then
  sed -i -E 's/^AutomaticLoginEnable *=.*/#  AutomaticLoginEnable = true/; s/^AutomaticLogin *=.*/#  AutomaticLogin = user1/' /etc/gdm3/daemon.conf
fi

# The live session runs from a RAM overlay. Indexers, updaters, telemetry, tuning made for the
# build laptop and VPN/VM daemons only slow it down, so they wait until Typhon is installed.
LIVE_OFF_SYSTEM=(
  kdump-tools.service
  tyhelp-telemetry.timer typhon-adshield-update.timer
  apt-daily.timer apt-daily-upgrade.timer unattended-upgrades.service fwupd-refresh.timer
  man-db.timer
  anacron.service anacron.timer dpkg-db-backup.timer sysstat.service
  tor.service openvpn.service qemu-kvm.service
  typhon-power-boot.service typhon-sleep-wakeups.service dell-ac-bypass-charge.service typhon-share-ble.service
)
LIVE_OFF_USER=(localsearch-3.service)
live_off() {
  mkdir -p "$1/$2.d"
  printf '[Unit]\n# Typhon live session: start only on an installed system.\nConditionKernelCommandLine=!boot=live\n' \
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

# Activate Typhon Plymouth boot animation as default. Its images are not in git; without the
# theme the distribution's spinner (or text) theme stays.
if [ -f /usr/share/plymouth/themes/typhon-boot/typhon-boot.plymouth ]; then
  plymouth-set-default-theme typhon-boot
else
  echo "CẢNH BÁO: không có theme Plymouth typhon-boot, giữ theme: $(plymouth-set-default-theme 2>/dev/null || echo none)" >&2
fi

# Every install must get its own SSH host keys, not the build machine's.
rm -f /etc/ssh/ssh_host_*
cat > /etc/systemd/system/typhon-ssh-hostkeys.service <<'UNIT'
[Unit]
Description=Generate SSH host keys on first boot
Before=ssh.service ssh.socket
ConditionPathExists=!/etc/ssh/ssh_host_ed25519_key
ConditionPathExists=/usr/bin/ssh-keygen

[Service]
Type=oneshot
ExecStart=/usr/bin/ssh-keygen -A

[Install]
WantedBy=multi-user.target
UNIT
mkdir -p /etc/systemd/system/multi-user.target.wants
ln -sf ../typhon-ssh-hostkeys.service /etc/systemd/system/multi-user.target.wants/typhon-ssh-hostkeys.service
# The live-session sudo rule must not reach installed systems (live-config adds its own).
rm -f /etc/sudoers.d/typhon-live

# Clean machine-id & personal logs for release
truncate -s 0 /etc/machine-id
rm -f /var/lib/dbus/machine-id
rm -rf /var/log/journal/* /tmp/*

# Regenerate initramfs with live-boot & typhon-boot Plymouth theme
update-initramfs -u -k all
CHROOT_EOF
}

# live/filesystem.squashfs (zstd) and live/filesystem.size.
typhon_make_squashfs() {
  mksquashfs "$ROOTFS" "$ISO_DIR/live/filesystem.squashfs" \
    -comp zstd -Xcompression-level 12 -b 1M -noappend -processors "$(nproc)"
  printf "%s" "$(du -sx --block-size=1 "$ROOTFS" | cut -f1)" > "$ISO_DIR/live/filesystem.size"
}

# md5sum.txt at the ISO root, to check a written USB stick.
typhon_write_md5sums() {
  (cd "$ISO_DIR" && find . -type f ! -name md5sum.txt ! -name boot.catalog -print0 | sort -z |
    xargs -0 md5sum > md5sum.txt)
}

# ISO GRUB menu: live entries plus the other systems found on the PC.
typhon_write_grub_cfg() {
cat > "$ISO_DIR/boot/grub/grub.cfg" <<'EOF'
insmod all_video
set gfxpayload=keep
search --no-floppy --set=root --file /.disk/info
set timeout=3
set default=0

menuentry "Khởi động Typhon @TYPHON_VERSION@" {
    linux /live/vmlinuz boot=live components quiet splash
    initrd /live/initrd
}

menuentry "Typhon @TYPHON_VERSION@ (Chế độ đồ họa an toàn)" {
    linux /live/vmlinuz boot=live components nomodeset quiet plymouth.enable=0
    initrd /live/initrd
}

# No boot animation, every boot message on screen: use this when boot hangs on the logo.
menuentry "Typhon @TYPHON_VERSION@ (Chẩn đoán khởi động, hiện log)" {
    linux /live/vmlinuz boot=live components plymouth.enable=0 systemd.show_status=1
    initrd /live/initrd
}

menuentry "Typhon @TYPHON_VERSION@ - TyHelp Recovery Console (Root Repair)" {
    linux /live/vmlinuz boot=live components systemd.unit=rescue.target
    initrd /live/initrd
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
  if search --no-floppy --set=lnxroot --file /EFI/debian/shimx64.efi; then
    menuentry "Typhon / Linux installed on this PC" {
      search --no-floppy --set=root --file /EFI/debian/shimx64.efi
      chainloader /EFI/debian/shimx64.efi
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
}
