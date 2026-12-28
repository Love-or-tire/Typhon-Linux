#!/bin/bash
# Purple team, round 3: sysmond with no guessable name at all, airdrop's system copy (web pages and other
# accounts refused), no root shell through pkexec in Typhon Help, only plain package names in the typhon CLI.
#   sudo bash scripts/typhon-harden-round3.sh        (backup first; can be run again)
set -euo pipefail
SYSMOND=9d66e76a0281c81fb76ed11a9b3002e01110618239363c655192224bfb1c48bd
HELP=42e11dc35e5fbdcc5c6a55ed5d2752e4cdeb3cbca530ad7f0c96e9220adfa186
CLI=a7c9cc8011199f5cb8cd2000eb31b6b85b5d9a87b018987b1de156be23fab5d2
AIRDROP=0710376fd15a2465f88b944551f9e2e9ac11094e93b6125ca0a2bb1f640a1d8f
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
REPO="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
OWNER=$(stat -c %U "$REPO")
BK=/var/backups/typhon-harden3-$(date +%Y%m%d-%H%M%S); mkdir -p "$BK"
fails=0
ok() { echo "OK   $*"; }
bad() { echo "FAIL $*"; fails=$((fails + 1)); }
put() { # source, target, sha256: the copy is checked, not the source, which its owner could still change
    [[ -e $2 ]] && cp -a --parents "$2" "$BK/"
    install -o root -g root -m 755 "$1" "$2.new"
    echo "$3  $2.new" | sha256sum -c --quiet || { rm -f "$2.new"; echo "not the reviewed file: $1" >&2; exit 1; }
    mv -f "$2.new" "$2"
}

# The state of a fresh boot, with both names already taken by a user: does sysmond get its file out?
SHM=/dev/shm; OUT=$SHM/typhon-sysmon.json
squat() {
    systemctl stop typhon-sysmond; rm -rf "$OUT" "$SHM"/typhon-sysmon.*aside
    runuser -u "$OWNER" -- mkdir -p "$OUT/keep" "$SHM/typhon-sysmon.aside/keep"
    systemctl start typhon-sysmond; sleep 4
    if [[ -f $OUT ]]; then echo works; else echo stuck; fi
    systemctl stop typhon-sysmond; rm -rf "$OUT" "$SHM"/typhon-sysmon.*aside
    systemctl start typhon-sysmond
}
before=$(squat)

put "$REPO/core/rust/daemons/typhon-sysmond/target/release/typhon-sysmond" /usr/local/bin/typhon-sysmond $SYSMOND
put "$REPO/core/rust/services/typhon-help/target/release/typhon-help" /usr/local/bin/typhon-help $HELP
put "$REPO/core/rust/target/release/typhon" /usr/local/bin/typhon $CLI
put "$REPO/core/rust/target/release/typhon-airdrop-byhand" /usr/libexec/typhon/typhon-airdrop-byhand $AIRDROP

echo "== checks"
after=$(squat); echo "     sysmond with both names taken at the start: $before before, $after now"
[[ $after == works ]] && ok "sysmond starts anyway" || bad "sysmond is stuck"
sleep 3; (( $(date +%s) - $(stat -c %Y "$OUT") <= 3 )) && ok "sysmond writes: $(cat "$OUT")" || bad "sysmond does not write"

code() { runuser -u "$1" -- curl -s -m 5 -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:5890/api/cam-event?ev=noop" || true; }
own=$(code "$OWNER"); other=$(code nobody)
[[ $own == 200 ]] && ok "airdrop serves $OWNER" || bad "airdrop answers $OWNER with $own"
[[ $other == 403 ]] && ok "airdrop refuses another account" || bad "airdrop answers another account with $other"

said=$(runuser -u "$OWNER" -- /usr/local/bin/typhon install -- --purge </dev/null 2>&1) || true
[[ $said == *"not a package name"* ]] && ok "typhon CLI refuses an option as a package" || bad "typhon CLI"
/usr/local/bin/typhon-help --help >/dev/null && ok "typhon-help runs" || bad "typhon-help"
for u in typhon-sysmond ufw tyhelpd; do systemctl is-active -q $u && ok "$u is running" || bad "$u is not running"; done
echo; echo "backup: $BK"; echo "ALL DONE, $fails failed"
exit $(( fails > 0 ))
