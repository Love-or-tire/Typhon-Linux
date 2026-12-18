#!/usr/bin/env bash
# audit-and-clean.sh — Kiểm toán, tổ chức thư mục gọn gàng và dọn dẹp rác an toàn cho Typhon Linux.
#
# Cách dùng:
#   ./scripts/audit-and-clean.sh                 # Chế độ kiểm toán & liệt kê (không xóa tệp nào)
#   ./scripts/audit-and-clean.sh --organize      # Tổ chức gọn các script/installer lẻ ở $HOME vào ~/Projects/typhon-admin-scripts & ~/Downloads/Installers
#   ./scripts/audit-and-clean.sh --clean-safe    # Dọn dẹp an toàn cache tạm (thumbnails, pip, npm/_cacache, __pycache__, tệp rỗng 0B, thùng rác)
#   sudo ./scripts/audit-and-clean.sh --system   # Dọn apt cache, gói mồ côi (autoremove), cấu hình rc còn sót và hút gọn systemd journal
#
# CAM KẾT AN TOÀN: Không bao giờ xóa dữ liệu cá nhân (Documents, Pictures, Videos, Music), mã nguồn dự án đang làm việc hoặc cấu hình hệ thống.

set -euo pipefail

DO_ORGANIZE=0
DO_CLEAN_SAFE=0
DO_SYSTEM=0

for arg in "$@"; do
  case "$arg" in
    --organize)   DO_ORGANIZE=1 ;;
    --clean-safe) DO_CLEAN_SAFE=1 ;;
    --system)     DO_SYSTEM=1 ;;
    -h|--help)    sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "Tham số không hợp lệ: $arg" >&2; exit 2 ;;
  esac
done

TARGET_HOME="${SUDO_USER:+$(getent passwd "$SUDO_USER" | cut -d: -f6)}"
TARGET_HOME="${TARGET_HOME:-$HOME}"

section() { printf '\n================================================================\n== %s\n================================================================\n' "$*"; }

section "1. Tổng quan dung lượng ổ đĩa & RAM / zram"
df -h / "$TARGET_HOME" 2>/dev/null | uniq || df -h /
free -h 2>/dev/null || true
swapon --show 2>/dev/null || true

section "2. Top 15 thư mục sử dụng nhiều dung lượng nhất trong $TARGET_HOME"
du -xh --max-depth=1 "$TARGET_HOME" 2>/dev/null | sort -hr | head -n 15 || true

section "3. Chi tiết bộ nhớ đệm (~/.cache) có thể tái sinh"
if [ -d "$TARGET_HOME/.cache" ]; then
  du -xh --max-depth=1 "$TARGET_HOME/.cache" 2>/dev/null | sort -hr | head -n 12 || true
fi

section "4. Tệp lẻ ở thư mục gốc $TARGET_HOME & các mục cần xác nhận thủ công"
echo "Các mục lớn KHÔNG tự động xóa (cần người dùng xác nhận nếu không còn dùng):"
for item in \
  "$TARGET_HOME/.cache/typhon-wt-target" \
  "$TARGET_HOME/.cache/go-build" \
  "$TARGET_HOME/typhon-out" \
  "$TARGET_HOME/typhon-100" \
  "$TARGET_HOME/typhon-debian" \
  "$TARGET_HOME/typhon-wt-debian"; do
  if [ -e "$item" ]; then
    printf "  - %-45s : %s\n" "$item" "$(du -sh "$item" 2>/dev/null | cut -f1)"
  fi
done

if [ "$DO_ORGANIZE" -eq 1 ]; then
  section "5. Tổ chức thư mục $TARGET_HOME gọn gàng, dễ tra cứu"
  ADMIN_DIR="$TARGET_HOME/Projects/typhon-admin-scripts"
  INST_DIR="$TARGET_HOME/Downloads/Installers"
  mkdir -p "$ADMIN_DIR" "$INST_DIR"

  for shf in \
    cai-chrome.sh \
    go-thunderbird.sh \
    typhon-build-kernel.sh \
    typhon-cai-deb.sh \
    typhon-cai-goi.sh \
    typhon-dung-iso.sh \
    typhon-go-app.sh \
    typhon-hoan-tac-deb.sh; do
    if [ -f "$TARGET_HOME/$shf" ]; then
      mv -f "$TARGET_HOME/$shf" "$ADMIN_DIR/$shf"
      ln -sf "$ADMIN_DIR/$shf" "$TARGET_HOME/$shf"
      echo "Đã gom gọn $shf -> $ADMIN_DIR/$shf (giữ symlink tương thích)"
    fi
  done

  if [ -f "$TARGET_HOME/google-chrome-stable_current_amd64.deb" ]; then
    mv -f "$TARGET_HOME/google-chrome-stable_current_amd64.deb" "$INST_DIR/"
    echo "Đã chuyển gói cài đặt lẻ google-chrome-stable_current_amd64.deb -> $INST_DIR/"
  fi
fi

if [ "$DO_CLEAN_SAFE" -eq 1 ]; then
  section "6. Dọn dẹp an toàn bộ nhớ đệm tạm & tệp rác 0 byte"
  if [ -f "$TARGET_HOME/aegis.zip" ] && [ ! -s "$TARGET_HOME/aegis.zip" ]; then
    rm -f "$TARGET_HOME/aegis.zip"
    echo "Đã xóa tệp rỗng 0 byte: $TARGET_HOME/aegis.zip"
  fi
  for cdir in \
    "$TARGET_HOME/.cache/thumbnails" \
    "$TARGET_HOME/.cache/pip" \
    "$TARGET_HOME/.npm/_cacache/tmp" \
    "$TARGET_HOME/.local/share/Trash/files" \
    "$TARGET_HOME/.local/share/Trash/info"; do
    if [ -d "$cdir" ]; then
      rm -rf "$cdir"
      echo "Đã làm sạch cache tạm: $cdir"
    fi
  done
  find "$TARGET_HOME/typhon-src" -name "__pycache__" -type d -prune -exec rm -rf {} + 2>/dev/null || true
  echo "Đã dọn sạch __pycache__ trong typhon-src."
fi

if [ "$DO_SYSTEM" -eq 1 ]; then
  section "7. Dọn dẹp gói mồ côi hệ thống, cấu hình thừa & systemd journal"
  if [ "$(id -u)" -ne 0 ]; then
    echo "Cần chạy kèm sudo cho cờ --system." >&2
    exit 1
  fi
  apt-get autoremove --purge -y
  apt-get clean
  rc_pkgs="$(dpkg -l | awk '/^rc/ {print $2}')"
  if [ -n "$rc_pkgs" ]; then
    # shellcheck disable=SC2086
    dpkg --purge $rc_pkgs || true
  fi
  journalctl --vacuum-size=50M || true
  echo "Hoàn tất dọn dẹp cấp hệ thống."
fi
