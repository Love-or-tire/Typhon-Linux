#!/bin/bash
# Windows Hello-style sign-in: the fingerprint is tried first for everything that asks for a password
# (sudo, the permission dialogs, su, console login, lock screen), and the password stays as the fallback.
# GNOME's login and lock screen already use it (org.gnome.login-screen enable-fingerprint-authentication).
#
#   sudo bash typhon-fingerprint.sh          enable
#   sudo bash typhon-fingerprint.sh --undo   put /etc/pam.d back from the newest backup
#
# Needs a fingerprint enrolled for the user (Settings > Users, or `fprintd-enroll`). Backs up /etc/pam.d first.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive

if [[ ${1:-} == --undo ]]; then
    BK=$(ls -dt /var/backups/typhon-fingerprint-* 2>/dev/null | head -1)
    [[ -n $BK ]] || { echo "no backup found" >&2; exit 1; }
    cp -a "$BK/pam.d/." /etc/pam.d/
    pam-auth-update --remove fprintd 2>/dev/null || true
    echo "restored from $BK"
    exit 0
fi

command -v fprintd-list >/dev/null || apt-get install -y fprintd libpam-fprintd
BK=/var/backups/typhon-fingerprint-$(date +%Y%m%d-%H%M%S)
mkdir -p "$BK"
cp -a /etc/pam.d "$BK/"

# sudo had its own fingerprint line; common-auth now carries it, so a second one would ask twice.
if grep -q '^auth.*pam_fprintd.so' /etc/pam.d/sudo; then
    sed -i 's/^\(auth.*pam_fprintd\.so.*\)$/# typhon: now in common-auth\n# \1/' /etc/pam.d/sudo
fi

# Allow local logged-in users to verify fingerprints from any background process/tab/window
# (e.g., Agent sudo calls or Typhon Hello WebAuthn while the user is in another app/tab).
install -d /etc/polkit-1/rules.d
cat > /etc/polkit-1/rules.d/50-typhon-fprintd.rules <<'POLKIT'
/* Typhon OS: allow fingerprint verification from any tab, background app, systemd --user service, or Agent sudo */
polkit.addRule(function(action, subject) {
    if (action.id === "net.reactivated.fprint.device.verify" &&
        (subject.local || subject.isInGroup("sudo") || subject.isInGroup("adm"))) {
        return polkit.Result.YES;
    }
});
POLKIT
chmod 644 /etc/polkit-1/rules.d/50-typhon-fprintd.rules

# Parallel always-on fingerprint on GDM login/lock screen (Windows Hello style, no timeout)
# and generous 60s/5-try window in common-auth so background sudo/polkit prompts accept a finger
# touch even while the user is watching YouTube in another tab/window.
pam-auth-update --enable fprintd
grep -n pam_fprintd /etc/pam.d/common-auth || { echo "fprintd did not get into common-auth" >&2; exit 1; }
sed -i 's/pam_fprintd\.so.*/pam_fprintd.so max-tries=20 timeout=300/' /etc/pam.d/common-auth
if [[ -f /etc/pam.d/gdm-fingerprint ]]; then
    sed -i 's/^\(auth[[:space:]]\+required[[:space:]]\+pam_fprintd\.so\).*/\1 max-tries=999 timeout=86400/' /etc/pam.d/gdm-fingerprint
fi

gsettings_set() { runuser -u "${SUDO_USER:-root}" -- env DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$(id -u "${SUDO_USER:-root}")/bus" gsettings "$@" 2>/dev/null || true; }
gsettings_set set org.gnome.login-screen enable-fingerprint-authentication true

echo "backup: $BK"
echo "ALL DONE: try 'sudo true' (touch the sensor), then lock the screen (Super+L) and touch it again"
