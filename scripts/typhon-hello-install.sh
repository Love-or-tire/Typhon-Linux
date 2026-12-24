#!/bin/bash
# Typhon Hello: passkeys in Chrome unlocked with the fingerprint (a virtual FIDO2 security key).
#   sudo bash typhon-hello-install.sh           install and start it for the user who ran sudo
#   sudo bash typhon-hello-install.sh --undo    stop and remove it (the credentials in ~/.local/share/typhon-hello stay)
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
HERE="$(dirname "$(readlink -f "$0")")"
SRC="$HERE/../core/system/hello"
BIN="$HERE/../core/rust/services/typhon-hello/target/release/typhon-hello"
U=${SUDO_USER:?run it with sudo from your own account}
UID_=$(id -u "$U")
as_user() { runuser -u "$U" -- env XDG_RUNTIME_DIR="/run/user/$UID_" DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$UID_/bus" "$@"; }

if [[ ${1:-} == --undo ]]; then
    as_user systemctl --user disable --now typhon-hello.service 2>/dev/null || true
    systemctl --global disable typhon-hello.service 2>/dev/null || true
    rm -f /etc/systemd/user/typhon-hello.service /etc/udev/rules.d/70-typhon-hello.rules /usr/local/bin/typhon-hello \
        /etc/modules-load.d/typhon-hello.conf
    udevadm control --reload
    echo "removed (credentials kept in ~$U/.local/share/typhon-hello)"
    exit 0
fi

command -v fprintd-verify >/dev/null || { echo "fprintd is not installed (apt install fprintd)" >&2; exit 1; }
[[ -x $BIN ]] || { echo "build it first: (cd core/rust/services/typhon-hello && cargo build --release)" >&2; exit 1; }
as_user "$BIN" --selftest 2>/dev/null

BK=/var/backups/typhon-hello-$(date +%Y%m%d-%H%M%S)
mkdir -p "$BK"
cp -a /etc/pam.d "$BK/pam.d"   # not changed here: a copy of the working fingerprint + password sign-in
for f in /usr/local/bin/typhon-hello /etc/udev/rules.d/70-typhon-hello.rules /etc/systemd/user/typhon-hello.service; do
    [[ -e $f ]] && cp -a "$f" "$BK/" || true
done

install -m 755 "$BIN" /usr/local/bin/typhon-hello
install -m 644 "$SRC/70-typhon-hello.rules" /etc/udev/rules.d/70-typhon-hello.rules
install -m 644 "$SRC/typhon-hello.service" /etc/systemd/user/typhon-hello.service
echo uhid > /etc/modules-load.d/typhon-hello.conf
modprobe uhid
udevadm control --reload
udevadm trigger --subsystem-match=misc --sysname-match=uhid
install -d -m 700 -o "$U" -g "$U" "$(getent passwd "$U" | cut -d: -f6)/.local/share/typhon-hello"
udevadm settle
getfacl /dev/uhid 2>/dev/null | grep "user:$U" || echo "note: /dev/uhid has no ACL for $U yet (log out and in once)"

systemctl --global enable typhon-hello.service
as_user systemctl --user daemon-reload
as_user systemctl --user restart typhon-hello.service
sleep 2
as_user systemctl --user --no-pager status typhon-hello.service | head -8 || true
echo "backup: $BK"
echo "ALL DONE: on a site that offers passkeys, choose the security key and touch the fingerprint sensor"
