#!/bin/bash
# Runs ~/typhon-cleanup-plan.md: deletes the duplicate ISOs (each kept once, checked by hash first),
# moves old stages/backups into ~/typhon-archive. No sudo.
set -euo pipefail
H=/home/phuc; D=$H/typhon-linux/typhon-data-2026-12-12/typhon-linux
del_if_same() {  # del_if_same KEEP DROP
    [[ -f $2 && -f $1 ]] || { echo "skip (missing): $2"; return; }
    if cmp -s "$1" "$2"; then rm -f -- "$2" && echo "deleted $2"; else echo "NOT identical, kept: $2"; fi
}
R=$H/typhon-src/core/build/release/old-before-whitesur-2026-12-12
del_if_same "$R/typhon-1.0.1-amd64.iso" "$D/iso/typhon-1.0.1-amd64.iso"
del_if_same "$R/typhon-1.0.1-amd64.iso" "$D/src/core/build/release/old-before-whitesur-2026-12-12/typhon-1.0.1-amd64.iso"
del_if_same "$R/typhon-1.0.1-amd64-whitesur-2026-12-12.iso" "$D/src/core/build/release/old-before-whitesur-2026-12-12/typhon-1.0.1-amd64-whitesur-2026-12-12.iso"
del_if_same "$H/typhon-linux/typhon-1.0.0-amd64.iso" "$D/iso/typhon-1.0.0-amd64.iso"
del_if_same "$H/.wine-zalo/drive_c/users/phuc/AppData/Local/zalo-updater/installer.exe" "$H/Downloads/zalo/ZaloSetup-26.11.12.exe"
A=$H/typhon-archive; mkdir -p "$A/stages" "$A/backups" "$H/typhon-src/scripts/legacy"
for s in "$H"/typhon-stage-20261218 "$H"/typhon-stage-20261218-?; do [[ -d $s ]] && mv -- "$s" "$A/stages/"; done
for b in "$H"/typhon-backup-*; do [[ -d $b ]] && mv -- "$b" "$A/backups/"; done
for f in "$H"/typhon-*.sh; do [[ -f $f ]] && mv -- "$f" "$H/typhon-src/scripts/legacy/"; done
[[ -f $H/typhon-release-public.asc ]] && mv -- "$H/typhon-release-public.asc" "$H/typhon-src/"
mv -- "$H"/typhon-cleanup-*.md "$A/" 2>/dev/null || true
echo "CLEANUP DONE"; df -h "$H" | tail -1
