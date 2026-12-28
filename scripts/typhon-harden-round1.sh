#!/bin/bash
# Purple team, round 1: puts the patched root programs and tighter permissions on this machine (backup first).
#   sudo bash scripts/typhon-harden-round1.sh
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
REPO="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
BK=/var/backups/typhon-harden-$(date +%Y%m%d-%H%M%S); mkdir -p "$BK"
put() { # source, target, mode, sha256 (programs only)
    [[ -e $2 ]] && cp -a --parents "$2" "$BK/"
    install -o root -g root -m "$3" "$1" "$2.new"
    if [[ -n ${4:-} ]] && ! echo "$4  $2.new" | sha256sum -c --quiet; then rm -f "$2.new"; echo "not the reviewed file: $1" >&2; exit 1; fi
    mv -f "$2.new" "$2"
}
put "$REPO/core/rust/daemons/typhon-sysmond/target/release/typhon-sysmond" /usr/local/bin/typhon-sysmond 755 c072a49c74fac54c8ee1c58e4f949b96a1d23c3e03b2a9ce99789a9a0f0c52f2
put "$REPO/core/rust/services/typhon-help/target/release/typhon-help" /usr/local/bin/typhon-help 755 f413d70f77fffeb4a34355a7bf66e05debc91916a50566054ac3172def1642a3
put "$REPO/core/rust/target/release/tyhelp-report" /usr/libexec/typhon/tyhelp-report 755 00c700459591de75c61d79391065e60d1078ec6e33c08b20972ed3a28e9d062d
put "$REPO/core/system/typhon-sysmond.service" /etc/systemd/system/typhon-sysmond.service 644
put "$REPO/core/build/tyhelp/tyhelp-telemetry.service" /etc/systemd/system/tyhelp-telemetry.service 644

# Code that every session loads belongs to root.
chown -hR root:root "/usr/share/gnome-shell/typhon/typhon-system-monitor@typhon.os"
[[ -d /opt/antigravity ]] && chown -hR root:root /opt/antigravity

# Members of lxd become root without a password as soon as LXD is installed. It is not.
if ! command -v lxd >/dev/null && getent group lxd | grep -q "[:,]${SUDO_USER:-}\b"; then gpasswd -d "$SUDO_USER" lxd; fi

cat > /etc/sysctl.d/60-typhon-hardening.conf <<'S'
net.ipv4.conf.all.send_redirects = 0
net.ipv4.conf.default.send_redirects = 0
net.core.bpf_jit_harden = 2
kernel.kptr_restrict = 2
S
sysctl -q -p /etc/sysctl.d/60-typhon-hardening.conf

systemctl daemon-reload
systemctl restart typhon-sysmond
sleep 3
echo "== checks"
systemctl is-active typhon-sysmond ufw
[[ $(($(date +%s) - $(stat -c %Y /dev/shm/typhon-sysmon.json))) -le 3 ]] && echo "OK sysmond writes: $(cat /dev/shm/typhon-sysmon.json)" || echo "FAIL sysmond"
find /usr /opt /etc -xdev ! -type l \( -user "${SUDO_USER:-root}" -o -perm -o+w \) ! -user root -print 2>/dev/null | sed -n '1,5s/^/FAIL still writable: /p'
awk -F: '$2==""{print "FAIL empty password: "$1}' /etc/shadow
grep -REn '^[^#]*NOPASSWD' /etc/sudoers /etc/sudoers.d || echo "OK no NOPASSWD"
[[ -s /root/.ssh/authorized_keys ]] && echo "NOTE root has authorized_keys" || echo "OK root has no authorized_keys"
awk -F: '$3==0{print "uid 0: "$1}' /etc/passwd
echo "v6 policy: $(ip6tables -S INPUT | head -1); 3389 rules v6: $(ip6tables -S | grep -c 'dport 3389' || true)"
ls -la /etc/polkit-1/rules.d /var/spool/cron/crontabs 2>/dev/null
echo "== files root changed in /etc /usr /root since the attack began (13:44)"
find /etc /usr/local /usr/bin /usr/sbin /usr/lib/systemd /root /var/spool/cron -xdev -type f -newermt "2026-12-28 13:44" -printf '%TT %u %p\n' 2>/dev/null | cut -c1-8,19- | sed -n 1,40p || true
echo "backup: $BK"; echo "ALL DONE"
