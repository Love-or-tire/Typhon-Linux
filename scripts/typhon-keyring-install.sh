#!/bin/bash
# Logging in with the fingerprint also opens the login keyring, so nothing asks for its password afterwards.
#   sudo bash typhon-keyring-install.sh          install, then check what the TPM keeps (asks for the password if needed)
#   sudo bash typhon-keyring-install.sh --pam    install only, without asking
#   sudo bash typhon-keyring-install.sh --undo   take it out of the login (typed passwords work the same either way)
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
SRC="$(dirname "$(readlink -f "$0")")/../core/system/keyring"
MODDIR=$(dirname "$(find /usr/lib /lib -name pam_gnome_keyring.so -print -quit)")
[[ -d $MODDIR && $MODDIR != . ]] || { echo "libpam-gnome-keyring is not installed" >&2; exit 1; }
FILES=()
for f in gdm-password gdm-fingerprint; do [[ -f /etc/pam.d/$f ]] && FILES+=("/etc/pam.d/$f"); done

if [[ ${1:-} == --undo ]]; then
    sed -i '/pam_typhon_keyring\.so/d' "${FILES[@]}"
    echo "removed from the login (sudo typhon-keyring-seal --forget also removes the sealed password)"
    exit 0
fi

command -v tpm2_unseal >/dev/null || apt-get install -y tpm2-tools
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
cc -shared -fPIC -O2 -Wall -Wextra -Wl,-z,relro,-z,now -o "$W/pam_typhon_keyring.so" "$SRC/pam_typhon_keyring.c" -lpam

BK=/var/backups/typhon-keyring-$(date +%Y%m%d-%H%M%S)
mkdir -p "$BK"
cp -a /etc/pam.d "$BK/pam.d"
for f in "$MODDIR/pam_typhon_keyring.so" /usr/libexec/typhon/keyring-unseal /usr/local/sbin/typhon-keyring-seal; do
    [[ -e $f ]] && cp -a "$f" "$BK/"
done

install -d /usr/libexec/typhon
install -m 755 "$SRC/keyring-unseal" "$SRC/keyring-opens" /usr/libexec/typhon/
install -m 755 "$SRC/typhon-keyring-seal" /usr/local/sbin/
install -m 644 "$W/pam_typhon_keyring.so" "$MODDIR/pam_typhon_keyring.so.new"
mv "$MODDIR/pam_typhon_keyring.so.new" "$MODDIR/pam_typhon_keyring.so"   # in one step: a login may be reading it

# What the first version sealed belonged to nobody in particular.
O=/var/lib/typhon/keyring
if [[ -f $O/sealed.pub && -f $O/sealed.priv && -n ${SUDO_USER:-} && $SUDO_USER != root ]]; then
    N=$O/$(id -u "$SUDO_USER")
    mkdir -p -m 700 "$N"
    if [[ ! -e $N/sealed.pub ]]; then mv "$O/sealed.pub" "$O/sealed.priv" "$N/"; fi
fi

# Right before pam_gnome_keyring, which is only reached once the finger or the password was accepted.
for f in "${FILES[@]}"; do
    cp -a "$f" "$W/pam"
    sed '/pam_typhon_keyring\.so/d; s/^auth[[:space:]]\+optional[[:space:]]\+pam_gnome_keyring\.so.*$/auth    optional        pam_typhon_keyring.so\n&/' "$f" > "$W/pam"
    [[ $(grep -c pam_typhon_keyring "$W/pam") == 1 ]] || { echo "$f: no pam_gnome_keyring line, left as it was" >&2; continue; }
    cat "$W/pam" > "$f.typhon-new"; chmod --reference="$f" "$f.typhon-new"; chown --reference="$f" "$f.typhon-new"
    mv "$f.typhon-new" "$f"
done
grep -H pam_typhon_keyring "${FILES[@]}"
echo "backup: $BK"
if [[ ${1:-} != --pam ]]; then
    typhon-keyring-seal --check || typhon-keyring-seal
fi
echo "KEYRING DONE"
