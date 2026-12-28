#!/bin/bash
# Purple team, round 2: sysmond without a guessable name, RDP only on Tailscale's interface, telemetry over
# https and without its resend loop, /opt/zalo owned by root. Backup first; can be run again.
#   sudo bash scripts/typhon-harden-round2.sh
set -euo pipefail
SYSMOND=c072a49c74fac54c8ee1c58e4f949b96a1d23c3e03b2a9ce99789a9a0f0c52f2
REPORT=00c700459591de75c61d79391065e60d1078ec6e33c08b20972ed3a28e9d062d
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
REPO="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
OWNER=$(stat -c %U "$REPO")
BK=/var/backups/typhon-harden2-$(date +%Y%m%d-%H%M%S); mkdir -p "$BK"
fails=0
ok() { echo "OK   $*"; }
bad() { echo "FAIL $*"; fails=$((fails + 1)); }

put() { # source, target, sha256: the copy is checked, not the source, which its owner could still change
    [[ -e $2 ]] && cp -a --parents "$2" "$BK/"
    install -o root -g root -m 755 "$1" "$2.new"
    echo "$3  $2.new" | sha256sum -c --quiet || { rm -f "$2.new"; echo "not the reviewed file: $1" >&2; exit 1; }
    mv -f "$2.new" "$2"
}
put "$REPO/core/rust/daemons/typhon-sysmond/target/release/typhon-sysmond" /usr/local/bin/typhon-sysmond $SYSMOND
put "$REPO/core/rust/target/release/tyhelp-report" /usr/libexec/typhon/tyhelp-report $REPORT
systemctl restart typhon-sysmond

# Zalo's folders are 700: opened for reading first, or its user could not start it any more.
if [[ -d /opt/zalo ]]; then
    find /opt/zalo -printf '%m %u:%g %p\n' > "$BK/zalo-owners.txt"
    chmod -R go+rX,go-w /opt/zalo
    chown -hR root:root /opt/zalo
fi

# A machine on another network (not Tailscale) that holds an address of 100.64.0.0/10.
NS=typhon-h2
cleanup() { ip netns del $NS 2>/dev/null || true; ip link del veth-h2 2>/dev/null || true; }
trap cleanup EXIT; cleanup
# A test that cannot be set up must not keep the rule below from being changed.
{ ip netns add $NS && ip link add veth-h2 type veth peer name veth-h2p && ip link set veth-h2p netns $NS &&
  ip addr add 100.127.250.1/30 dev veth-h2 && ip addr add 192.168.199.1/24 dev veth-h2 && ip link set veth-h2 up &&
  ip -n $NS addr add 100.127.250.2/30 dev veth-h2p && ip -n $NS addr add 192.168.199.250/24 dev veth-h2p &&
  ip -n $NS link set veth-h2p up && sleep 2; } || echo "the test machine could not be set up"
try() { ip netns exec $NS timeout 3 bash -c "echo > /dev/tcp/$1/$2" 2>/dev/null; }
rdp() { try 100.127.250.1 3389 && echo open || echo closed; }
before=$(rdp)

# RDP: the address alone proves nothing, 100.64.0.0/10 is also what carriers give out (CGNAT).
if ufw status | grep -q "^Status: active"; then
    cp -a /etc/ufw/user.rules /etc/ufw/user6.rules "$BK/"
    ufw allow in on tailscale0 from 100.64.0.0/10 to any port 3389 comment 'RDP qua Tailscale'
    ufw --force delete allow from 100.64.0.0/10 to any port 3389 || true
fi

echo; echo "== checks"
fresh() { sleep 4; (( $(date +%s) - $(stat -c %Y /dev/shm/typhon-sysmon.json) <= 3 )); }
T=/dev/shm/.typhon-sysmon.json.tmp
fresh && ok "sysmond writes" || bad "sysmond does not write"
if [[ ! -e $T && ! -L $T ]]; then
    runuser -u "$OWNER" -- mkdir "$T"
    fresh && ok "sysmond writes with a directory under the old name" || bad "sysmond: directory squat"
    runuser -u "$OWNER" -- rmdir "$T"
    runuser -u "$OWNER" -- ln -s /root/purple-poc "$T"
    fresh && ok "sysmond writes with a link under the old name" || bad "sysmond: link"
    runuser -u "$OWNER" -- rm "$T"
    [[ -e /root/purple-poc ]] && bad "something was written to /root" || ok "nothing was written to /root"
fi

try 192.168.199.1 5890 && ok "control: a LAN machine reaches airdrop" || bad "control: the test machine reaches nothing, the RDP result below says nothing"
after=$(rdp); echo "     RDP from a 100.64/10 address outside Tailscale: $before before, $after now"
[[ $after == closed ]] && ok "RDP closed there" || bad "RDP open there"
cleanup
ufw status | grep 3389 || bad "no RDP rule at all"

if [[ -d /opt/zalo ]]; then
    n=$(runuser -u "$OWNER" -- find /opt/zalo ! -type l ! -readable 2>/dev/null | wc -l) || true
    (( n == 0 )) && runuser -u "$OWNER" -- test -x /opt/zalo/AppRun && ok "Zalo readable for $OWNER" || bad "Zalo: $n entries closed to $OWNER"
fi
left=$(find /usr /opt /etc -xdev ! -type l -user "$OWNER" -print 2>/dev/null | wc -l) || true
(( left == 0 )) && ok "no system file belongs to $OWNER" || bad "$left system files belong to $OWNER"

# Round 1 stopped before these.
empty=$(awk -F: '$2==""{print $1}' /etc/shadow); [[ -z $empty ]] && ok "no empty password" || bad "empty password: $empty"
grep -REqs '^[^#]*NOPASSWD' /etc/sudoers /etc/sudoers.d && bad "NOPASSWD in sudoers" || ok "no NOPASSWD"
[[ -s /root/.ssh/authorized_keys ]] && bad "root has authorized_keys" || ok "root has no authorized_keys"
zero=$(awk -F: '$3==0{print $1}' /etc/passwd | xargs); [[ $zero == root ]] && ok "only root has uid 0" || bad "uid 0: $zero"
echo "-- polkit rules and crontabs of root:"; ls -la /etc/polkit-1/rules.d /var/spool/cron/crontabs 2>/dev/null || true
echo "-- system files changed since the attack began (28 Dec 13:44):"
find /etc /root /usr/local /usr/bin /usr/sbin /usr/libexec /usr/lib/systemd /var/spool/cron -xdev -type f -newermt "2026-12-28 13:44" -printf '%TH:%TM %u %p\n' 2>/dev/null | sort || true
echo; echo "backup: $BK"; echo "ALL DONE, $fails failed"
exit $(( fails > 0 ))
