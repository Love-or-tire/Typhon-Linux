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
    for f in "${FILES[@]}"; do if [[ -e $BK/$f ]]; then cp -a --remove-destination "$BK/$f" "/$f"; fi; done
    for f in etc/systemd/user/macos-power-daemon.service usr/local/bin/macos-power-daemon; do
        if [[ -e $BK/$f ]]; then cp -a --remove-destination "$BK/$f" "/$f"; fi
    done
    if [[ -e $BK/old-daemon-enabled ]]; then systemctl --global enable macos-power-daemon.service; fi
else
    BIN=$REPO/core/rust/target/release/typhon-powerd
    [[ -x $BIN ]] || { echo "build it first: (cd core/rust && cargo build --release -p typhon-powerd)" >&2; exit 1; }
    BK=/var/backups/typhon-power-$(date +%Y%m%d-%H%M%S)
    # Run again with the same version: keep the first backup as the one --undo goes back to.
    if cmp -s "$BIN" /usr/libexec/typhon/typhon-powerd && ls -d /var/backups/typhon-power-* >/dev/null 2>&1; then
        BK=$(ls -dt /var/backups/typhon-power-* | head -1)
    else
        for f in "${FILES[@]}"; do if [[ -e /$f ]]; then install -d "$BK/$(dirname "$f")"; cp -a "/$f" "$BK/$f"; fi; done
    fi
    install -m644 "$REPO/core/system/power/typhon-power.conf" /etc/modprobe.d/typhon-power.conf
    install -m644 "$REPO/core/system/power/80-typhon-power.rules" /etc/udev/rules.d/80-typhon-power.rules
    install -m755 "$BIN" /usr/libexec/typhon/typhon-powerd
    install -m644 "$REPO/core/rust/services/typhon-powerd/data/typhon-powerd.service" /usr/lib/systemd/user/typhon-powerd.service
    if [[ $(systemctl --global is-enabled macos-power-daemon.service 2>/dev/null) == enabled ]]; then install -d "$BK"; touch "$BK/old-daemon-enabled"; fi
    # Older copies of the same daemon. Two of them at once held every app on the slow cores.
    systemctl --global disable macos-power-daemon.service mac-power-optimizer.service power-guard.service 2>/dev/null || true
    for f in etc/systemd/user/macos-power-daemon.service usr/local/bin/macos-power-daemon; do
        if [[ -e /$f ]]; then install -d "$BK/$(dirname "$f")"; mv "/$f" "$BK/$f"; fi
    done
    echo "backup: $BK"
fi
systemctl daemon-reload
udevadm control --reload
systemctl restart typhon-powerd-system.service
# Switch the running session over now: the new daemon frees the apps the old one was holding back.
U=${SUDO_USER:-}
if [[ -n $U && -S /run/user/$(id -u "$U")/bus ]]; then
    as_user() { runuser -u "$U" -- env XDG_RUNTIME_DIR="/run/user/$(id -u "$U")" "$@"; }
    if [[ ${1:-} != --undo ]]; then as_user systemctl --user stop macos-power-daemon.service mac-power-optimizer.service 2>/dev/null || true; fi
    as_user systemctl --user daemon-reload
    as_user systemctl --user restart typhon-powerd.service
fi
update-initramfs -u
echo "ASPM: $(cat /sys/module/pcie_aspm/parameters/policy)"
echo "ALL DONE: reboot"
