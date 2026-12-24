#!/bin/bash
# Battery settings on this machine: one power daemon, full PCIe power saving, panel self refresh at the chip's default.
#   sudo bash scripts/typhon-apply-power.sh          then reboot (i915 options are read at boot)
#   sudo bash scripts/typhon-apply-power.sh --undo   put the files back from the newest backup
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
REPO="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
FILES=(etc/modprobe.d/typhon-power.conf etc/udev/rules.d/80-typhon-power.rules usr/libexec/typhon/typhon-powerd usr/lib/systemd/user/typhon-powerd.service)
if [[ ${1:-} == --undo ]]; then
    BK=$(ls -dt /var/backups/typhon-power-* 2>/dev/null | head -1)
    [[ -n $BK ]] || { echo "no backup found" >&2; exit 1; }
    for f in "${FILES[@]}"; do [[ -e $BK/$f ]] && cp -a "$BK/$f" "/$f"; done
    systemctl --global enable macos-power-daemon.service 2>/dev/null || true
else
    BIN=$REPO/core/rust/target/release/typhon-powerd
    [[ -x $BIN ]] || { echo "build it first: (cd core/rust && cargo build --release -p typhon-powerd)" >&2; exit 1; }
    BK=/var/backups/typhon-power-$(date +%Y%m%d-%H%M%S)
    for f in "${FILES[@]}"; do [[ -e /$f ]] && install -D "/$f" "$BK/$f"; done
    install -m644 "$REPO/core/system/power/typhon-power.conf" /etc/modprobe.d/typhon-power.conf
    install -m644 "$REPO/core/system/power/80-typhon-power.rules" /etc/udev/rules.d/80-typhon-power.rules
    install -m755 "$BIN" /usr/libexec/typhon/typhon-powerd
    install -m644 "$REPO/core/rust/services/typhon-powerd/data/typhon-powerd.service" /usr/lib/systemd/user/typhon-powerd.service
    systemctl --global disable macos-power-daemon.service 2>/dev/null || true
    echo "backup: $BK"
fi
systemctl daemon-reload
udevadm control --reload
systemctl restart typhon-powerd-system.service
update-initramfs -u
echo "ASPM: $(cat /sys/module/pcie_aspm/parameters/policy)"
echo "ALL DONE: reboot"
