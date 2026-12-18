#!/usr/bin/env bash
# Ghi Typhon ISO (TYPHON_VERSION, mặc định 1.0.1) ra USB Boot an toàn (tự động chặn ghi nhầm ổ hệ thống & USB P)
set -euo pipefail

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "Cách dùng: sudo $0 /dev/sdX [đường-dẫn-iso]"
  echo "Danh sách USB đang cắm:"
  lsblk -o NAME,SIZE,TRAN,LABEL,MOUNTPOINT | grep -E 'NAME|usb' || true
  exit 1
fi

TARGET="$1"
TYPHON_VERSION="${TYPHON_VERSION:-1.0.1}"
ISO="${2:-$(cd "$(dirname "$0")/.." && pwd)/release/typhon-$TYPHON_VERSION-amd64.iso}"
SIG="$ISO.asc"

if [[ "$TARGET" == *nvme* ]] || [[ "$TARGET" == *loop* ]]; then
  echo "CHẶN AN TOÀN: Không được phép ghi lên ổ hệ thống ($TARGET)!"
  exit 1
fi

LABEL=$(lsblk -no LABEL "$TARGET" 2>/dev/null | tr -d '[:space:]' || true)
if [[ "$LABEL" == "P" ]]; then
  echo "CHẶN AN TOÀN: $TARGET là USB P chứa dữ liệu & backup của bạn! Hãy cắm USB boot Typhon riêng."
  exit 1
fi

if [ ! -f "$ISO" ]; then
  echo "Không tìm thấy $ISO"
  exit 1
fi

echo "[1/3] Xác minh chữ ký số GPG bản Typhon $TYPHON_VERSION..."
sudo -u "${SUDO_USER:-root}" gpg --verify "$SIG" "$ISO"

echo "[2/3] Gỡ mount các phân vùng trên $TARGET..."
umount "${TARGET}"* 2>/dev/null || true

echo "[3/3] Đang ghi Typhon $TYPHON_VERSION ra $TARGET..."
dd if="$ISO" of="$TARGET" bs=4M status=progress oflag=sync
sync
echo "HOÀN TẤT! USB $TARGET đã sẵn sàng boot Typhon $TYPHON_VERSION."
