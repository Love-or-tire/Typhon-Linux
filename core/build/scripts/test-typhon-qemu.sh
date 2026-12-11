#!/usr/bin/env bash
# Kiểm thử khởi động Typhon ISO (TYPHON_VERSION, mặc định 1.0.1) trong QEMU/KVM
set -euo pipefail
ISO="${1:-$(cd "$(dirname "$0")/.." && pwd)/release/typhon-${TYPHON_VERSION:-1.0.1}-amd64.iso}"
if [ ! -f "$ISO" ]; then
  echo "Chưa thấy file ISO tại $ISO — hãy chạy build-typhon-iso.sh trước."
  exit 1
fi
KVM_OPT=""
[ -w /dev/kvm ] && KVM_OPT="-enable-kvm -cpu host"
OVMF="/usr/share/OVMF/OVMF_CODE_4M.fd"
BIOS_OPT=""
[ -f "$OVMF" ] && BIOS_OPT="-bios $OVMF"

exec qemu-system-x86_64 $KVM_OPT $BIOS_OPT \
  -m 4096 -smp 4 \
  -cdrom "$ISO" \
  -boot d \
  -vga virtio -display gtk,gl=on \
  -net nic -net user
