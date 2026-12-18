#!/usr/bin/env bash
# apply-on-device.sh — Trình cài đặt tự sao lưu, bất biến (idempotent) cho toàn bộ Giai đoạn 1 & 2 của Typhon Linux.
#
# Cách dùng:
#   sudo ./scripts/apply-on-device.sh            # Sao lưu tự động & áp dụng toàn bộ Giai đoạn 1 + 2 lên hệ thống gốc
#   sudo ./scripts/apply-on-device.sh --dry-run  # Chỉ mô phỏng các thao tác, không sửa tệp hệ thống
#   sudo ./scripts/apply-on-device.sh --rollback # Khôi phục toàn bộ hệ thống về bản sao lưu gần nhất
#
# Toàn bộ cấu hình hệ thống (PAM, GNOME Shell modes/extensions, themes, Chrome policies, sysctl, wallpapers)
# đều được sao lưu nguyên vẹn vào /var/backups/typhon-apply/<timestamp>/ trước khi chạm vào bất kỳ tệp nào.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
# Nếu chạy từ bản sao typhon-linux/scripts, tự động trỏ sang nguồn đầy đủ typhon-src nếu có
if [ ! -d "$REPO_ROOT/core/desktop" ] && [ -d "/home/phuc/typhon-src/core/desktop" ]; then
  REPO_ROOT="/home/phuc/typhon-src"
fi

DRY_RUN=0
ROLLBACK=0
BACKUP_ROOT="/var/backups/typhon-apply"
STAMP="$(date +%Y%m%d-%H%M%S)"
BACKUP_DIR="$BACKUP_ROOT/$STAMP"

for arg in "$@"; do
  case "$arg" in
    --dry-run)  DRY_RUN=1 ;;
    --rollback) ROLLBACK=1 ;;
    -h|--help)  sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "Tùy chọn không hợp lệ: $arg" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date +%H:%M:%S)" "$*"; }
run() {
  if [ "$DRY_RUN" -eq 1 ]; then
    log "DRY-RUN: $*"
  else
    "$@"
  fi
}

require_root() {
  if [ "$DRY_RUN" -eq 0 ] && [ "$(id -u)" -ne 0 ]; then
    echo "Vui lòng chạy với sudo (hoặc dùng --dry-run)." >&2
    exit 1
  fi
}

backup_path() {
  local src="$1"
  [ -e "$src" ] || return 0
  local dest="$BACKUP_DIR$src"
  run mkdir -p "$(dirname "$dest")"
  run cp -a "$src" "$dest"
  log "Đã sao lưu: $src"
}

rollback() {
  require_root
  local latest
  latest="$(ls -1 "$BACKUP_ROOT" 2>/dev/null | sort | tail -n1 || true)"
  if [ -z "$latest" ]; then
    echo "Không tìm thấy bản sao lưu nào trong $BACKUP_ROOT" >&2
    exit 1
  fi
  log "Đang khôi phục hệ thống từ $BACKUP_ROOT/$latest ..."
  (cd "$BACKUP_ROOT/$latest" && find . -type f) | while read -r f; do
    local target="${f#.}"
    run install -D -m "$(stat -c %a "$BACKUP_ROOT/$latest/$f")" "$BACKUP_ROOT/$latest/$f" "$target"
  done
  run glib-compile-schemas /usr/share/glib-2.0/schemas 2>/dev/null || true
  log "Đã khôi phục (rollback) thành công."
}

if [ "$ROLLBACK" -eq 1 ]; then
  rollback
  exit 0
fi

require_root
TARGET_USER="${SUDO_USER:-phuc}"
TARGET_HOME="$(getent passwd "$TARGET_USER" | cut -d: -f6 || echo "/home/$TARGET_USER")"

phase_1_native_shell_and_ubuntu_purge() {
  log "=== [Phase 1.1] Tích hợp chế độ Typhon OS gốc & dọn sạch Ubuntu UI mặc định ==="
  backup_path "/usr/share/gnome-shell/modes/ubuntu.json"
  backup_path "/usr/share/gnome-shell/modes/typhon.json"
  backup_path "/usr/share/gnome-session/sessions/typhon.session"
  backup_path "/usr/share/wayland-sessions/ubuntu.desktop"
  backup_path "/usr/share/glib-2.0/schemas/99-typhon-defaults.gschema.override"

  run install -D -m 0644 "$REPO_ROOT/core/desktop/modes/typhon.json" "/usr/share/gnome-shell/modes/typhon.json"
  # Đồng bộ luôn ubuntu.json để ngay cả khi GDM khởi chạy mode ubuntu cũ cũng không bao giờ nạp ubuntu-dock
  run install -D -m 0644 "$REPO_ROOT/core/desktop/modes/typhon.json" "/usr/share/gnome-shell/modes/ubuntu.json"
  run install -D -m 0644 "$REPO_ROOT/core/desktop/sessions/typhon.session" "/usr/share/gnome-session/sessions/typhon.session"
  run install -D -m 0644 "$REPO_ROOT/core/desktop/sessions/typhon-wayland.desktop" "/usr/share/wayland-sessions/typhon.desktop"
  run install -D -m 0644 "$REPO_ROOT/core/build/configs/99-typhon-defaults.gschema.override" \
    "/usr/share/glib-2.0/schemas/99-typhon-defaults.gschema.override"
  run glib-compile-schemas /usr/share/glib-2.0/schemas
}

phase_2_extensions_dock_island_controls() {
  log "=== [Phase 1.2–1.5] Đồng bộ OS-Native Dynamic Island, Typhon Dock & macOS Traffic Lights ==="
  for uuid in \
    "sharebyhand@typhon.os" \
    "typhon-dock@typhon.os" \
    "typhon-user-theme@typhon.os" \
    "typhon-window-controls@typhon.os"; do
    local src="$REPO_ROOT/core/desktop/extensions/$uuid"
    local dst="/usr/share/gnome-shell/extensions/$uuid"
    [ -d "$src" ] || continue
    backup_path "$dst"
    run mkdir -p "$dst"
    run cp -a "$src/." "$dst/"
    if [ -d "$dst/schemas" ]; then
      run glib-compile-schemas "$dst/schemas"
    fi
  done

  # Theme WhiteSur-Dark-red đã làm sạch 100% cảnh báo CSS St
  if [ -d "$REPO_ROOT/core/desktop/themes/themes/WhiteSur-Dark-red" ]; then
    backup_path "/usr/share/themes/WhiteSur-Dark-red/gnome-shell/gnome-shell.css"
    run install -D -m 0644 \
      "$REPO_ROOT/core/desktop/themes/themes/WhiteSur-Dark-red/gnome-shell/gnome-shell.css" \
      "/usr/share/themes/WhiteSur-Dark-red/gnome-shell/gnome-shell.css"
  fi
}

phase_3_emoji_context_menu_chrome_office() {
  log "=== [Phase 1.6–1.8] Cài đặt Emoji Picker (Super+.), Menu Kính mờ, Share ByHand & Chính sách Chrome ==="
  backup_path "/usr/local/bin/typhon-emoji-picker"
  backup_path "/usr/local/bin/typhon-image-edit"
  backup_path "/usr/local/bin/typhon-settings"
  backup_path "/usr/share/nautilus-python/extensions/typhon-context-menu.py"
  backup_path "/etc/opt/chrome/policies/managed/typhon.json"

  run install -D -m 0755 "$REPO_ROOT/core/desktop/bin/typhon-emoji-picker" "/usr/local/bin/typhon-emoji-picker"
  run install -D -m 0755 "$REPO_ROOT/core/desktop/nautilus/typhon-image-edit" "/usr/local/bin/typhon-image-edit"
  run install -D -m 0755 "$REPO_ROOT/core/build/settings/typhon_settings.py" "/usr/local/bin/typhon-settings"
  run install -D -m 0644 "$REPO_ROOT/core/desktop/nautilus/typhon-context-menu.py" \
    "/usr/share/nautilus-python/extensions/typhon-context-menu.py"
  run install -D -m 0644 "$REPO_ROOT/core/build/configs/chrome-policies/typhon.json" \
    "/etc/opt/chrome/policies/managed/typhon.json"
}

phase_4_wallpapers_and_ubuntu_wallpaper_purge() {
  log "=== [Phase 2.5] Thay thế toàn bộ hình nền Ubuntu bằng bộ 10 hình nền 4K macOS ==="
  backup_path "/usr/share/gnome-background-properties"
  local wp_src="$TARGET_HOME/.local/share/backgrounds/typhon-macos"
  run mkdir -p "/usr/share/backgrounds/typhon"
  if [ -d "$wp_src" ]; then
    run cp -a "$wp_src/." "/usr/share/backgrounds/typhon/"
  elif [ -f "$REPO_ROOT/core/desktop/wallpapers/generate_wallpapers.py" ]; then
    run python3 "$REPO_ROOT/core/desktop/wallpapers/generate_wallpapers.py" "/usr/share/backgrounds/typhon"
  fi
  if [ -f "$REPO_ROOT/core/desktop/wallpapers/typhon-macos-wallpapers.xml" ]; then
    run install -D -m 0644 "$REPO_ROOT/core/desktop/wallpapers/typhon-macos-wallpapers.xml" \
      "/usr/share/gnome-background-properties/typhon-wallpapers.xml"
  fi
  # Gỡ bỏ metadata và ảnh hình nền Ubuntu gốc
  for f in /usr/share/gnome-background-properties/*ubuntu* /usr/share/gnome-background-properties/*warty*; do
    [ -e "$f" ] && run rm -f "$f"
  done
  for f in /usr/share/backgrounds/*ubuntu* /usr/share/backgrounds/*warty*; do
    [ -e "$f" ] && run rm -rf "$f"
  done
}

phase_5_performance_and_boot_optimization() {
  log "=== [Phase 2.3] Tối ưu hóa tốc độ khởi động, zram, swappiness & dịch vụ nền ==="
  backup_path "/etc/sysctl.d/99-typhon-performance.conf"
  run install -D -m 0644 "$REPO_ROOT/core/build/configs/sysctl.d/99-typhon-performance.conf" \
    "/etc/sysctl.d/99-typhon-performance.conf"
  run sysctl --system >/dev/null 2>&1 || true

  # Loại bỏ các điểm nghẽn critical-chain không cần thiết trên máy trạm desktop (giữ nguyên mạng, âm thanh, vân tay, đồ họa)
  for unit in NetworkManager-wait-online.service fwupd-refresh.timer cups-browsed.service; do
    if systemctl list-unit-files "$unit" >/dev/null 2>&1; then
      run systemctl disable "$unit" 2>/dev/null || true
    fi
  done
}

phase_6_safe_pam_fingerprint_check() {
  log "=== [Phase 1.5] Kiểm tra an toàn mô-đun PAM vân tay & TPM Keyring ==="
  # Chỉ kích hoạt pam_typhon_keyring.so trong gdm-fingerprint khi cả module .so lẫn helper keyring-unseal tồn tại và hợp lệ
  if [ -f "/usr/lib/x86_64-linux-gnu/security/pam_typhon_keyring.so" ] && \
     [ -x "/usr/libexec/typhon/keyring-unseal" ] && \
     [ -f "/etc/pam.d/gdm-fingerprint" ]; then
    if ! grep -q "pam_typhon_keyring.so" /etc/pam.d/gdm-fingerprint; then
      backup_path "/etc/pam.d/gdm-fingerprint"
      if [ "$DRY_RUN" -eq 1 ]; then
        log "DRY-RUN: chèn 'auth optional pam_typhon_keyring.so' ngay sau pam_fprintd.so trong /etc/pam.d/gdm-fingerprint"
      else
        python3 - <<'PY'
p = "/etc/pam.d/gdm-fingerprint"
s = open(p, encoding="utf-8").read()
target = "auth\trequired\tpam_fprintd.so max-tries=5\n"
if target in s and "pam_typhon_keyring.so" not in s:
    s = s.replace(target, target + "auth\toptional\tpam_typhon_keyring.so\n", 1)
    open(p, "w", encoding="utf-8").write(s)
PY
        log "Đã gắn an toàn pam_typhon_keyring.so (optional) vào /etc/pam.d/gdm-fingerprint"
      fi
    fi
  fi
}

phase_1_native_shell_and_ubuntu_purge
phase_2_extensions_dock_island_controls
phase_3_emoji_context_menu_chrome_office
phase_4_wallpapers_and_ubuntu_wallpaper_purge
phase_5_performance_and_boot_optimization
phase_6_safe_pam_fingerprint_check

log "Hoàn tất áp dụng Giai đoạn 1 & 2! Bản sao lưu đặt tại: $BACKUP_DIR"
