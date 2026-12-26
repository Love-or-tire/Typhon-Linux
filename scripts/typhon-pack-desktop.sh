#!/bin/bash
# Rebuild typhon-desktop.tar.zst: the previous release tarball plus what changed in this repo
# (island and window controls, Share ByHand for Chrome, Typhon Hello passkeys, fingerprint login helpers).
#   bash scripts/typhon-pack-desktop.sh <old typhon-desktop.tar.zst> <output dir>
set -euo pipefail
OLD=${1:?old typhon-desktop.tar.zst}; OUT=${2:?output dir}
REPO="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
T=$(mktemp -d); trap 'rm -rf -- "$T"' EXIT
mkdir -p "$OUT"
echo "unpacking $OLD"; tar --zstd -xf "$OLD" -C "$T" --no-same-owner

X=$T/usr/share/gnome-shell/extensions
for e in sharebyhand@typhon.os typhon-window-controls@typhon.os typhon-user-theme@typhon.os typhon-greeter-island@typhon.os typhon-system-monitor@typhon.os; do
    if [[ -d "$REPO/core/desktop/extensions/$e" ]]; then
        rm -rf "$X/$e"; cp -a "$REPO/core/desktop/extensions/$e" "$X/$e"
    fi
done

install -d "$T/etc/skel/.config"
cat > "$T/etc/skel/.config/chrome-flags.conf" <<'EOF'
--enable-gpu-rasterization
--enable-zero-copy
--ignore-gpu-blocklist
--enable-features=VaapiVideoDecoder,VaapiIgnoreDriverChecks,ParallelDownloading,BackForwardCache,HighEfficiencyModeAvailable,BatterySaverModeAvailable
--disable-features=InterestFeedContentSuggestions
--renderer-process-limit=8
--disk-cache-size=1073741824
EOF
cat > "$T/etc/skel/.config/electron-flags.conf" <<'EOF'
--ozone-platform-hint=auto
--enable-gpu-rasterization
--enable-zero-copy
EOF

# One set of window buttons in every app
bash "$REPO/scripts/typhon-app-buttons.sh" "$T/etc/skel"
rm -f "$T"/etc/skel/.config/gtk-[34].0/gtk.css.before-*
rm -rf "$X"/compiz-alike-magic-lamp-effect*

C=$T/usr/share/typhon/chrome
rm -rf "$C"; mkdir -p "$C"
cp -a "$REPO/core/desktop/chrome/sharebyhand-extension" "$C/"
install -m 644 "$REPO/core/desktop/chrome/dist/sharebyhand.crx" "$REPO/core/desktop/chrome/dist/updates.xml" "$C/"
VER=$(grep -o "version='[^']*'" "$REPO/core/desktop/chrome/dist/updates.xml" | tail -1 | cut -d"'" -f2)
install -d "$T/etc/opt/chrome/policies/managed"
rm -rf "$T/usr/share/gnome-shell/extensions/tilingshell@ferrarodomenico.com"
# AirDrop daemon without the clipboard poller (it mapped a hidden window every 0.5 s on GNOME). Built from core/rust.
if [ -x "$REPO/core/rust/target/release/typhon-airdrop-byhand" ]; then
    install -Dm755 "$REPO/core/rust/target/release/typhon-airdrop-byhand" "$T/usr/libexec/typhon/typhon-airdrop-byhand"
else echo "WARNING: build typhon-airdrop-byhand first (cargo build --release -p typhon-airdrop-byhand in core/rust)" >&2; fi
sed -i "s/'tilingshell@ferrarodomenico.com', //; s/, 'tilingshell@ferrarodomenico.com'//" "$T"/etc/dconf/db/local.d/10-typhon-desktop
cat > "$T/etc/opt/chrome/policies/managed/typhon-adblock.json" <<JSON
{
  "ExtensionInstallForcelist": [
    "ddkjiahejlhfcafbddmgiahcphecmpfh;https://clients2.google.com/service/update2/crx",
    "aechlimadfcpfgokpklknpcanlddkklb;file:///usr/share/typhon/chrome/updates.xml?v=$VER"
  ],
  "DefaultPopupsSetting": 2,
  "AbusiveExperienceInterventionEnforce": true,
  "AdsSettingForIntrusiveAdsSites": 2,
  "3rdparty": { "extensions": { "ddkjiahejlhfcafbddmgiahcphecmpfh": { "defaultFiltering": "complete" } } }
}
JSON

H=$REPO/core/system/hello
RUST_HELLO="$REPO/core/rust/services/typhon-hello/target/release/typhon-hello"
RUST_HELP="$REPO/core/rust/services/typhon-help/target/release/typhon-help"
RUST_SYSMOND="$REPO/core/rust/daemons/typhon-sysmond/target/release/typhon-sysmond"
RUST_CLI="$REPO/core/rust/target/release/typhon"
RUST_FLASH="$REPO/core/rust/tools/typhon-flash/target/release/typhon-flash"

if [[ -x "$RUST_HELLO" ]]; then
    install -Dm755 "$RUST_HELLO" "$T/usr/local/bin/typhon-hello"
else
    install -Dm755 "$H/typhon-hello" "$T/usr/local/bin/typhon-hello"
fi
install -Dm644 "$H/70-typhon-hello.rules" "$T/etc/udev/rules.d/70-typhon-hello.rules"
install -Dm644 "$H/typhon-hello.service" "$T/etc/systemd/user/typhon-hello.service"
install -d "$T/etc/systemd/user/default.target.wants" "$T/etc/modules-load.d"
ln -sf ../typhon-hello.service "$T/etc/systemd/user/default.target.wants/typhon-hello.service"
echo uhid > "$T/etc/modules-load.d/typhon-hello.conf"
# Its Chrome extension, and the way the extension reaches the service (the same files as typhon-hello-install.sh)
HELLO_DIST=$REPO/core/desktop/chrome/dist
install -m 644 "$HELLO_DIST/typhon-hello.crx" "$HELLO_DIST/typhon-hello.xml" "$C/"
install -Dm644 "$H/os.typhon.hello.json" "$T/etc/opt/chrome/native-messaging-hosts/os.typhon.hello.json"
HELLO_ID=$(grep -o "appid='[a-p]*'" "$HELLO_DIST/typhon-hello.xml" | cut -d"'" -f2)
HELLO_VER=$(grep -o "<updatecheck .*version='[^']*'" "$HELLO_DIST/typhon-hello.xml" | sed "s/.*version='//; s/'//")
cat > "$T/etc/opt/chrome/policies/managed/typhon-hello.json" <<JSON
{"ExtensionSettings": {"$HELLO_ID": {"installation_mode": "force_installed", "update_url": "file:///usr/share/typhon/chrome/typhon-hello.xml?v=$HELLO_VER", "override_update_url": true, "minimum_version_required": "$HELLO_VER"}}}
JSON

if [[ -x "$RUST_SYSMOND" ]]; then
    install -Dm755 "$RUST_SYSMOND" "$T/usr/local/bin/typhon-sysmond"
    install -Dm644 "$REPO/core/system/typhon-sysmond.service" "$T/etc/systemd/system/typhon-sysmond.service"
    install -d "$T/etc/systemd/system/multi-user.target.wants"
    ln -sf /etc/systemd/system/typhon-sysmond.service "$T/etc/systemd/system/multi-user.target.wants/typhon-sysmond.service"
fi
[[ -x "$RUST_HELP" ]] && install -Dm755 "$RUST_HELP" "$T/usr/local/bin/typhon-help" && ln -sf /usr/local/bin/typhon-help "$T/usr/local/bin/typhon-repair"
[[ -x "$RUST_CLI" ]] && install -Dm755 "$RUST_CLI" "$T/usr/local/bin/typhon"
[[ -x "$RUST_FLASH" ]] && install -Dm755 "$RUST_FLASH" "$T/usr/local/bin/typhon-flash"

RUST_LOCK="$REPO/core/rust/tools/typhon-lock/target/release/typhon-lock"
RUST_PAM="$REPO/core/rust/lib/pam-isle-notify/target/release/libpam_isle_notify.so"
for t in typhon-image-edit typhon-settings; do install -Dm755 "$REPO/apps/typhon-tools/$t" "$T/usr/local/bin/$t"; done
if [[ -x "$RUST_LOCK" ]]; then
    install -Dm755 "$RUST_LOCK" "$T/usr/local/bin/typhon-lock"
else
    install -Dm755 "$REPO/apps/typhon-tools/typhon-lock" "$T/usr/local/bin/typhon-lock"
fi
if [[ -f "$RUST_PAM" ]]; then
    install -Dm644 "$RUST_PAM" "$T/usr/lib/x86_64-linux-gnu/security/pam_isle_notify.so"
fi
install -Dm755 "$REPO/scripts/typhon-fingerprint.sh" "$T/usr/libexec/typhon/fingerprint-setup"

NEW=$OUT/typhon-desktop.tar.zst
(cd "$T" && tar --owner=0 --group=0 --numeric-owner --sort=name -c . | zstd -T0 -19 -q -f -o "$NEW")
(cd "$OUT" && sha256sum typhon-desktop.tar.zst > typhon-desktop.tar.zst.sha256 && cat typhon-desktop.tar.zst.sha256)
ls -la "$NEW"
