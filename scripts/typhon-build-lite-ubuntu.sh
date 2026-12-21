#!/usr/bin/env bash
# Typhon lite ISO on Ubuntu 26.04 (resolute): the base system, the Typhon desktop layer, the patched GNOME Shell,
# Settings and Help, and the one-click repair. The apps are NOT in the image: after installing, one command pulls
# them from the GitHub release:   sudo typhon-install
#
#   sudo bash scripts/typhon-build-lite-ubuntu.sh        (run from a clone of the repository; ~20 GB, ~30 min)
#
# Environment: TYPHON_VERSION (1.1.1), TYPHON_OUT (output ISO), TYPHON_MIRROR (Ubuntu mirror),
#              TYPHON_REL (release URL holding typhon-desktop.tar.zst and typhon-debs.tar)
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "Run with sudo" >&2; exit 1; }
# apt must never wait for the terminal (a stopped apt hangs the build)
exec </dev/null
export DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=a

REPO_DIR=$(cd "$(dirname "$0")/.." && pwd)
VER=${TYPHON_VERSION:-1.1.1}
SUITE=resolute
MIRROR=${TYPHON_MIRROR:-http://archive.ubuntu.com/ubuntu}
REL=${TYPHON_REL:-https://github.com/Love-or-tire/Typhon-Linux/releases/latest/download}
WORK=/var/tmp/typhon-lite
R=$WORK/rootfs
ISO=$WORK/iso
OUT=${TYPHON_OUT:-$WORK/typhon-$VER-lite-amd64.iso}
STOCK=(ubuntu-dock@ubuntu.com ding@rastersoft.com tiling-assistant@ubuntu.com)
say() { printf '\n\033[1;31m=== %s\033[0m\n' "$*"; }

umount_all() {
    for m in dev/pts dev proc sys run; do umount -lf "$R/$m" 2>/dev/null || true; done
}
trap umount_all EXIT

say "1/8 tools"
apt-get install -y --no-install-recommends debootstrap squashfs-tools xorriso mtools dosfstools \
    grub-efi-amd64-bin grub-pc-bin grub-common zstd curl ca-certificates >/dev/null

say "2/8 download the Typhon layer from the release (the same files users get)"
mkdir -p "$WORK/dl"
for f in typhon-desktop.tar.zst typhon-debs.tar; do
    curl -fL --retry 6 --retry-all-errors --retry-delay 5 --progress-bar -o "$WORK/dl/$f" "$REL/$f"
    curl -fsSL --retry 6 --retry-all-errors --retry-delay 5 -o "$WORK/dl/$f.sha256" "$REL/$f.sha256"
    (cd "$WORK/dl" && sha256sum -c "$f.sha256")
done

say "3/8 debootstrap $SUITE (minimal)"
umount_all
rm -rf "$R"; mkdir -p "$R" "$ISO/casper" "$ISO/boot/grub"
# A mirror can fail on single packages while syncing: try it twice, then the main Ubuntu archive.
for m in "$MIRROR" "$MIRROR" "http://archive.ubuntu.com/ubuntu"; do
    if debootstrap --variant=minbase --include=ca-certificates,gnupg "$SUITE" "$R" "$m"; then MIRROR="$m"; break; fi
    echo "debootstrap failed on $m, retrying"; umount_all; rm -rf "$R"; mkdir -p "$R"; sleep 5
done
[ -x "$R/bin/sh" ] || { echo "debootstrap failed on every mirror" >&2; exit 1; }

mount --bind /dev "$R/dev"; mount -t devpts devpts "$R/dev/pts"
mount -t proc proc "$R/proc"; mount -t sysfs sys "$R/sys"; mount -t tmpfs tmpfs "$R/run"
rm -f "$R/etc/resolv.conf"; cp /etc/resolv.conf "$R/etc/resolv.conf"
cat > "$R/etc/apt/sources.list" <<EOF
deb $MIRROR $SUITE main restricted universe multiverse
deb $MIRROR $SUITE-updates main restricted universe multiverse
deb http://security.ubuntu.com/ubuntu $SUITE-security main restricted universe multiverse
EOF
printf 'Acquire::Retries "5";\nAcquire::http::Timeout "30";\n' > "$R/etc/apt/apt.conf.d/99typhon-retries"
echo typhon > "$R/etc/hostname"
printf '#!/bin/sh\nexit 101\n' > "$R/usr/sbin/policy-rc.d"; chmod +x "$R/usr/sbin/policy-rc.d"   # no daemons in the chroot
chroot_do() { chroot "$R" env DEBIAN_FRONTEND=noninteractive LC_ALL=C "$@"; }

say "4/8 system and desktop packages"
chroot_do apt-get update -qq
chroot_do apt-get install -y --no-install-recommends \
    linux-generic casper initramfs-tools systemd-sysv sudo locales console-setup keyboard-configuration \
    network-manager network-manager-gnome openssh-client iproute2 iputils-ping curl wget less nano \
    gdm3 gnome-shell gnome-session gnome-control-center gnome-shell-extension-prefs nautilus \
    gnome-text-editor gnome-disk-utility gnome-system-monitor gnome-keyring yaru-theme-gtk yaru-theme-icon \
    yaru-theme-sound xdg-desktop-portal-gnome xdg-user-dirs-gtk gvfs gvfs-backends dconf-cli dconf-gsettings-backend \
    pipewire-audio pipewire-pulse wireplumber bluez ibus ibus-gtk4 ibus-unikey thermald \
    fonts-noto-core fonts-noto-color-emoji fonts-liberation plymouth plymouth-theme-spinner \
    zstd git zsh python3 python3-gi gir1.2-gtk-4.0 gir1.2-adw-1 yelp polkitd pkexec ptyxis \
    wl-clipboard shared-mime-info fprintd libpam-fprintd python3-cryptography \
    cups cups-browsed cups-filters ipp-usb avahi-daemon system-config-printer \
    printer-driver-gutenprint printer-driver-escpr printer-driver-hpcups \
    printer-driver-brlaser printer-driver-splix printer-driver-cups-pdf \
    openprinting-ppds foomatic-db-compressed-ppds
# nice to have; the build goes on without any of them
for p in ubiquity ubiquity-frontend-gtk ubiquity-casper ubiquity-ubuntu-artwork ubiquity-slideshow-ubuntu \
         gnome-calculator evince eog gnome-screenshot; do
    chroot_do apt-get install -y --no-install-recommends "$p" || echo "  (skipped $p)"
done
sed -i 's/^# *en_US.UTF-8/en_US.UTF-8/; s/^# *vi_VN UTF-8/vi_VN UTF-8/' "$R/etc/locale.gen"
chroot_do locale-gen en_US.UTF-8 vi_VN.UTF-8 >/dev/null
echo 'LANG=en_US.UTF-8' > "$R/etc/default/locale"

say "5/8 Typhon layer"
# desktop tarball, same as the installer does; the stock extensions that fight it are not installed at all
tar --zstd -xf "$WORK/dl/typhon-desktop.tar.zst" -C "$R" --no-same-owner --exclude=etc/dconf/db/local
# No Tiling Shell: window layouts live in the green traffic-light button (its own halves and quarters).
rm -rf "$R/usr/share/gnome-shell/extensions/tilingshell@ferrarodomenico.com"
sed -i "s/'tilingshell@ferrarodomenico.com', //; s/, 'tilingshell@ferrarodomenico.com'//" "$R"/etc/dconf/db/local.d/10-typhon-desktop
mkdir -p "$R/etc/dconf/profile"
printf 'user-db:user\nsystem-db:local\n' > "$R/etc/dconf/profile/user"
install -Dm644 "$REPO_DIR/core/build/configs/99-typhon-emoji.dconf" "$R/etc/dconf/db/local.d/99-typhon-emoji"
cat > "$R/etc/dconf/db/local.d/98-typhon-dock" <<'DOCK'
[org/gnome/shell/extensions/dash-to-dock]
require-pressure-to-show=false
show-delay=0.22
DOCK
chroot_do dconf update
chroot_do pam-auth-update --enable fprintd || true     # fingerprint for sudo, polkit and the lock screen
install -d "$R/etc/polkit-1/rules.d"
cat > "$R/etc/polkit-1/rules.d/50-typhon-fprintd.rules" <<'POLKIT'
/* Typhon OS: allow fingerprint verification from any tab, background app, systemd --user service, or Agent sudo */
polkit.addRule(function(action, subject) {
    if (action.id === "net.reactivated.fprint.device.verify" &&
        (subject.local || subject.isInGroup("sudo") || subject.isInGroup("adm"))) {
        return polkit.Result.YES;
    }
});
POLKIT
chmod 644 "$R/etc/polkit-1/rules.d/50-typhon-fprintd.rules"
if [[ -f $R/etc/pam.d/common-auth ]]; then
    sed -i 's/pam_fprintd\.so.*/pam_fprintd.so max-tries=20 timeout=300/' "$R/etc/pam.d/common-auth"
fi
if [[ -f $R/etc/pam.d/gdm-fingerprint ]]; then
    sed -i 's/^\(auth[[:space:]]\+required[[:space:]]\+pam_fprintd\.so\).*/\1 max-tries=999 timeout=86400/' "$R/etc/pam.d/gdm-fingerprint"
fi

# isled, the Dynamic Island's background service (GPL-3.0, upstream Isle release mirrored on apps-v1). Without it the
# island shows a red warning triangle on first boot. Only the daemon is installed, not Isle's own GNOME extension.
APPS_REL="https://github.com/Love-or-tire/Typhon-Linux/releases/download/apps-v1"
mkdir -p "$WORK/isle" && curl -fL --retry 3 -o "$WORK/isle/SHA256SUMS" "$APPS_REL/SHA256SUMS" \
    && curl -fL --retry 3 -o "$WORK/isle/isle.tar.gz" "$APPS_REL/isle-1.8.6-x86_64-linux.tar.gz"
(cd "$WORK/isle" && grep ' isle-1.8.6-x86_64-linux.tar.gz$' SHA256SUMS | sed 's| isle-1.8.6-x86_64-linux.tar.gz| isle.tar.gz|' | sha256sum -c -)
tar -xzf "$WORK/isle/isle.tar.gz" -C "$WORK/isle"
ID="$WORK/isle/isle-1.8.6-x86_64-linux"
install -m755 "$ID/bin/isled" "$ID/bin/isle-shelf" "$ID/bin/isle-whisper" "$R/usr/local/bin/"
install -m755 "$ID/scripts/isle-charge-limit" "$R/usr/local/bin/isle-charge-limit"
install -m755 "$ID/scripts/setup-voice.sh" "$R/usr/local/bin/isle-setup-voice"
mkdir -p "$R/etc/systemd/user/graphical-session.target.wants" "$R/usr/share/dbus-1/services"
sed 's|@BINDIR@|/usr/local/bin|' "$ID/data/isled.service" > "$R/etc/systemd/user/isled.service"
ln -sf ../isled.service "$R/etc/systemd/user/graphical-session.target.wants/isled.service"
for sv in Daemon ShelfWindow; do
    sed 's|@BINDIR@|/usr/local/bin|' "$ID/data/io.github.zickrian.isle.$sv.service" > "$R/usr/share/dbus-1/services/io.github.zickrian.isle.$sv.service"
done
for u in "${STOCK[@]}"; do rm -rf "$R/usr/share/gnome-shell/extensions/$u"; done

# patched GNOME Shell / Settings / Help: only when the Ubuntu build matches the one they were made on
mkdir -p "$R/tmp/debs"; tar -xf "$WORK/dl/typhon-debs.tar" -C "$R/tmp/debs"
want=()
for d in "$R"/tmp/debs/*.deb; do
    pkg=$(dpkg-deb -f "$d" Package); ver=$(dpkg-deb -f "$d" Version); base=${ver%+typhon*}
    cur=$(chroot "$R" dpkg-query -W -f='${Version}' "$pkg" 2>/dev/null || true)
    if [[ $cur == "$base" || $cur == "$ver" ]]; then want+=("/tmp/debs/$(basename "$d")")
    else echo "  skip $pkg: needs $base, image has ${cur:-none}"; fi
done
(( ${#want[@]} )) && chroot_do apt-get install -y --allow-downgrades "${want[@]}"
rm -rf "$R/tmp/debs"

# one-click repair from the GRUB menu and CLI (Rust typhon-help / typhon-repair)
REPAIR=$REPO_DIR/core/system/repair
RUST_HELP=$REPO_DIR/core/rust/services/typhon-help/target/release/typhon-help
if [[ -x "$RUST_HELP" ]]; then
    install -Dm755 "$RUST_HELP" "$R/usr/local/bin/typhon-help"
else
    install -Dm755 "$REPAIR/typhon-help" "$R/usr/local/bin/typhon-help"
fi
ln -sf /usr/local/bin/typhon-help "$R/usr/local/bin/typhon-repair"
install -Dm755 "$REPAIR/typhon-boot-repair" "$R/usr/libexec/typhon/boot-repair"
install -Dm755 "$REPAIR/42_typhon" "$R/etc/grub.d/42_typhon"
install -Dm644 "$REPAIR/typhon-boot-repair.target" "$R/etc/systemd/system/typhon-boot-repair.target"
install -Dm644 "$REPAIR/typhon-boot-repair.service" "$R/etc/systemd/system/typhon-boot-repair.service"
install -Dm644 "$REPAIR/io.typhon.help.boot-repair.policy" "$R/usr/share/polkit-1/actions/io.typhon.help.boot-repair.policy"
mkdir -p "$R/etc/systemd/system/multi-user.target.wants" "$R/etc/systemd/system/typhon-boot-repair.target.wants"
ln -sf /etc/systemd/system/typhon-boot-repair.service "$R/etc/systemd/system/multi-user.target.wants/typhon-boot-repair.service"
ln -sf /etc/systemd/system/typhon-boot-repair.service "$R/etc/systemd/system/typhon-boot-repair.target.wants/typhon-boot-repair.service"

# macOS-grade kernel power saving, PipeWire Studio Audio & Rust macos-power-daemon (user service)
POWER=$REPO_DIR/core/system/power
install -Dm644 "$POWER/99-typhon-powersave.conf" "$R/etc/sysctl.d/99-typhon-powersave.conf"
install -Dm644 "$POWER/typhon-power.conf" "$R/etc/modprobe.d/typhon-power.conf"
install -Dm644 "$POWER/80-typhon-power.rules" "$R/etc/udev/rules.d/80-typhon-power.rules"
install -Dm644 "$REPO_DIR/core/system/audio/51-typhon-speaker-boost.conf" "$R/etc/wireplumber/wireplumber.conf.d/51-typhon-speaker-boost.conf"
install -Dm644 "$REPO_DIR/core/system/audio/99-typhon-smart-dsp.conf" "$R/etc/pipewire/pipewire.conf.d/99-typhon-smart-dsp.conf"
RUST_POWERD=$REPO_DIR/core/rust/target/release/macos-power-daemon
if [[ -x "$RUST_POWERD" ]]; then
    install -Dm755 "$RUST_POWERD" "$R/usr/local/bin/macos-power-daemon"
    install -Dm644 "$POWER/macos-power-daemon.service" "$R/etc/systemd/user/macos-power-daemon.service"
    mkdir -p "$R/etc/systemd/user/default.target.wants"
    ln -sf ../macos-power-daemon.service "$R/etc/systemd/user/default.target.wants/macos-power-daemon.service"
fi

# Diagnostic & error telemetry (enabled by default out of the box; user can toggle off anytime in Help/Settings)
TYHELP=$REPO_DIR/core/build/tyhelp
install -Dm644 "$TYHELP/telemetry.conf" "$R/etc/typhon/telemetry.conf"
install -Dm755 "$TYHELP/telemetry-toggle" "$R/usr/libexec/typhon/telemetry-toggle"
install -Dm644 "$TYHELP/org.typhon.telemetry-toggle.policy" "$R/usr/share/polkit-1/actions/org.typhon.telemetry-toggle.policy"
install -Dm644 "$TYHELP/tyhelp-telemetry.service" "$R/etc/systemd/system/tyhelp-telemetry.service"
install -Dm644 "$TYHELP/tyhelp-telemetry.timer" "$R/etc/systemd/system/tyhelp-telemetry.timer"
mkdir -p "$R/etc/systemd/system/timers.target.wants"
ln -sf /etc/systemd/system/tyhelp-telemetry.timer "$R/etc/systemd/system/timers.target.wants/tyhelp-telemetry.timer"
RUST_REPORT=$REPO_DIR/core/rust/target/release/tyhelp-report
[[ -x "$RUST_REPORT" ]] && install -Dm755 "$RUST_REPORT" "$R/usr/libexec/typhon/tyhelp-report"

# the one short command that brings every app, Electron suite and developer tool
install -Dm755 /dev/stdin "$R/usr/local/bin/typhon-install" <<'EOS'
#!/bin/bash
# Downloads and installs every Typhon app (Chrome, Claude Desktop, Zalo, Zoom, Antigravity,
# Typhon Office Electron, Ghidra, jadx, Claude Code, and apt tools) in one command.
[[ $EUID -eq 0 ]] || exec sudo bash "$0" "$@"
exec bash <(curl -fsSL https://github.com/Love-or-tire/Typhon-Linux/releases/download/apps-v1/typhon-install-apps.sh) "$@"
EOS
install -d "$R/etc/skel"
cat > "$R/etc/motd" <<EOF
Typhon Linux $VER (lite) · user: typhon · sudo password: 2006
Install every app & Electron suite in one command:   sudo typhon-install
EOF

# Set default live sudo/unlock password to 2006 while keeping live autologin
install -Dm755 /dev/stdin "$R/usr/share/initramfs-tools/scripts/casper-bottom/26typhon_passwd" <<'EOS'
#!/bin/sh
PREREQ="25adduser"
case "${1:-}" in prereqs) echo "$PREREQ"; exit 0 ;; esac
. /scripts/casper-functions
USERNAME="${USERNAME:-typhon}"
printf '%s:2006\nroot:2006\n' "$USERNAME" | chroot /root chpasswd 2>/dev/null || true
if [ -d /root/etc/sudoers.d ]; then
    echo "${USERNAME} ALL=(ALL:ALL) ALL" > /root/etc/sudoers.d/casper
    chmod 0440 /root/etc/sudoers.d/casper
fi
EOS

# identity
sed -i "s/^PRETTY_NAME=.*/PRETTY_NAME=\"Typhon Linux $VER\"/; s/^NAME=.*/NAME=\"Typhon Linux\"/" "$R/etc/os-release"
echo "Typhon Linux $VER \\n \\l" > "$R/etc/issue"
# the live user
mkdir -p "$R/etc"
cat > "$R/etc/casper.conf" <<'EOF'
export USERNAME="typhon"
export USERFULLNAME="Typhon"
export HOST="typhon"
export BUILD_SYSTEM="Ubuntu"
export FLAVOUR="Typhon"
EOF
# boot splash theme from the repository (the spinner stays if it is missing)
if [[ -f $REPO_DIR/core/build/plymouth/typhon-boot/typhon-boot.plymouth ]]; then
    mkdir -p "$R/usr/share/plymouth/themes/typhon-boot"
    cp -a "$REPO_DIR"/core/build/plymouth/typhon-boot/. "$R/usr/share/plymouth/themes/typhon-boot/"
    chroot_do plymouth-set-default-theme typhon-boot || true
fi
chroot_do update-initramfs -u -k all

say "6/8 clean up"
# Restrict Dash to Dock bottom dwell & barrier trigger strictly to the actual dock width centered at bottom
DOCK_JS="$R/usr/share/gnome-shell/typhon/dash-to-dock@micxgx.gmail.com/docking.js"
if [[ -f "$DOCK_JS" ]]; then
    python3 -c '
p = "'"$DOCK_JS"'"
s = open(p).read()
old1 = "        } else if (this._position === St.Side.BOTTOM) {\n            shouldDwell = (y === this._monitor.y + this._monitor.height - 1) &&\n                (x > workArea.x) && (x < workArea.x + workArea.width);"
new1 = "        } else if (this._position === St.Side.BOTTOM) {\n            const dockW = Math.max(120, Math.min(workArea.width - 40, Math.round(this._slider?.width || this.dash?.width || 240)));\n            const centerX = this._monitor.x + this._monitor.width / 2;\n            shouldDwell = (y >= this._monitor.y + this._monitor.height - 2) &&\n                (x >= centerX - dockW / 2) && (x <= centerX + dockW / 2);"
if old1 in s:
    s = s.replace(old1, new1, 1)
old2 = "            } else if (this._position === St.Side.BOTTOM) {\n                x1 = workArea.x + 1;\n                x2 = workArea.x + workArea.width - 1;"
new2 = "            } else if (this._position === St.Side.BOTTOM) {\n                const dockW = Math.max(120, Math.min(workArea.width - 40, Math.round(this._slider?.width || this.dash?.width || 240)));\n                const centerX = Math.round(this._monitor.x + this._monitor.width / 2);\n                x1 = Math.round(centerX - dockW / 2);\n                x2 = Math.round(centerX + dockW / 2);"
if old2 in s:
    s = s.replace(old2, new2, 1)
open(p, "w").write(s)
'
fi
chroot_do apt-get purge -y info texinfo 2>/dev/null || true
rm -f "$R/usr/share/applications/info.desktop"
chroot_do apt-get clean
rm -rf "$R"/var/lib/apt/lists/* "$R"/tmp/* "$R"/var/tmp/* "$R/usr/sbin/policy-rc.d"
: > "$R/etc/machine-id"; rm -f "$R/var/lib/dbus/machine-id"
rm -f "$R/etc/resolv.conf"; ln -s ../run/systemd/resolve/stub-resolv.conf "$R/etc/resolv.conf"
find "$R/var/log" -type f -exec truncate -s 0 {} + 2>/dev/null || true
cp -L "$R"/boot/vmlinuz "$ISO/casper/vmlinuz" 2>/dev/null || cp -L "$(ls "$R"/boot/vmlinuz-* | tail -1)" "$ISO/casper/vmlinuz"
cp -L "$R"/boot/initrd.img "$ISO/casper/initrd" 2>/dev/null || cp -L "$(ls "$R"/boot/initrd.img-* | tail -1)" "$ISO/casper/initrd"
chroot "$R" dpkg-query -W --showformat='${Package} ${Version}\n' > "$ISO/casper/filesystem.manifest"
umount_all

say "7/8 squashfs"
rm -f "$ISO/casper/filesystem.squashfs"
mksquashfs "$R" "$ISO/casper/filesystem.squashfs" -comp zstd -Xcompression-level 15 -b 1M -noappend -no-progress \
    -e boot/vmlinuz* boot/initrd.img*
du -sx --block-size=1 "$R" | cut -f1 > "$ISO/casper/filesystem.size"
ls -la "$ISO/casper"

say "8/8 ISO"
cat > "$ISO/boot/grub/grub.cfg" <<EOF
set default=0
set timeout=6
insmod all_video
menuentry "Typhon Linux $VER (live)" {
    linux /casper/vmlinuz boot=casper quiet splash ---
    initrd /casper/initrd
}
menuentry "Typhon Linux $VER (safe graphics)" {
    linux /casper/vmlinuz boot=casper nomodeset ---
    initrd /casper/initrd
}
menuentry "Install Typhon Linux" {
    linux /casper/vmlinuz boot=casper only-ubiquity quiet splash ---
    initrd /casper/initrd
}
menuentry "Typhon Help - Auto Diagnose & Repair (1-Click)" {
    linux /casper/vmlinuz boot=casper typhon.repair=1 systemd.unit=typhon-boot-repair.target quiet loglevel=3 ---
    initrd /casper/initrd
}
EOF
rm -f "$OUT"
grub-mkrescue -o "$OUT" "$ISO" -- -volid "TYPHON_${VER//./_}" 2>&1 | tail -3
( cd "$(dirname "$OUT")" && sha256sum "$(basename "$OUT")" > "$(basename "$OUT").sha256" )
chown "${SUDO_USER:-root}:" "$OUT" "$OUT.sha256"
ls -la "$OUT"
echo "DONE: $OUT"
