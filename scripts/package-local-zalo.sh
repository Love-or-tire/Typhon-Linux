#!/usr/bin/env bash
# package-local-zalo.sh — Đóng gói toàn bộ bản Zalo đang hoạt động trên máy hiện tại (Zalo + Zalo 2 multi-account)
# thành gói cài đặt hoàn chỉnh `typhon-zalo_<version>_amd64.deb`, tự động tạo SHA-256, ký GPG và hỗ trợ đồng bộ lên Cloudflare R2.
#
# Cách dùng:
#   ./scripts/package-local-zalo.sh [THƯ_MỤC_ĐÍCH]               # Đóng gói .deb + .sha256 + chữ ký GPG (.asc nếu có khóa)
#   ./scripts/package-local-zalo.sh [THƯ_MỤC_ĐÍCH] --upload-r2   # Đóng gói, ký GPG và tải lên Cloudflare R2 (cần R2_BUCKET & AWS/Wrangler credentials)
#
# Lưu ý Bảo mật & Quyền riêng tư:
#   CHỈ đóng gói mã thực thi ứng dụng (/home/phuc/Applications/Zalo-App hoặc Zalo.AppImage), wrapper và .desktop/icons;
#   TUYỆT ĐỐI KHÔNG bao giờ đóng gói dữ liệu tin nhắn/phiên đăng nhập cá nhân trong ~/.config/Zalo hay ~/.config/zalo-2!

set -euo pipefail

OUT_DIR="./dist"
UPLOAD_R2=0
GPG_KEY_ID="${TYPHON_GPG_KEY_ID:-}"

for arg in "$@"; do
  case "$arg" in
    --upload-r2) UPLOAD_R2=1 ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    *) OUT_DIR="$arg" ;;
  esac
done

APP_SRC=""
VERSION="26.12.10"

if [ -d "$HOME/Applications/Zalo-App" ]; then
  APP_SRC="$HOME/Applications/Zalo-App"
elif [ -d "/opt/typhon/zalo" ]; then
  APP_SRC="/opt/typhon/zalo"
elif [ -f "$HOME/Applications/Zalo.AppImage" ]; then
  APP_SRC="$HOME/Applications/Zalo.AppImage"
fi

if [ -z "$APP_SRC" ]; then
  echo "Không tìm thấy bản cài đặt Zalo cục bộ (~/Applications/Zalo-App hoặc Zalo.AppImage)." >&2
  exit 1
fi

# Tự nhận diện phiên bản từ tên tệp AppImage gốc nếu có
for f in "$HOME"/Applications/Zalo-*.AppImage; do
  if [ -e "$f" ]; then
    v="$(basename "$f" | sed -n 's/^Zalo-\([0-9.]*\)-.*/\1/p')"
    [ -n "$v" ] && VERSION="$v"
    break
  fi
done

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
PKG_NAME="typhon-zalo"
DEB_FILE="$OUT_DIR/${PKG_NAME}_${VERSION}_amd64.deb"
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/typhon-zalo-deb.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT

echo "[1/4] Chuẩn bị cây gói Debian cho Zalo ($VERSION) từ $APP_SRC ..."
mkdir -p \
  "$STAGE/DEBIAN" \
  "$STAGE/opt/typhon/zalo" \
  "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor/512x512/apps"

if [ -d "$APP_SRC" ]; then
  cp -a "$APP_SRC/." "$STAGE/opt/typhon/zalo/"
  # Cấp quyền đọc chuẩn hệ thống cho toàn bộ thư mục con trong /opt/typhon/zalo
  chmod -R a+rX "$STAGE/opt/typhon/zalo"
else
  # Giải nén từ AppImage nếu máy chỉ có file AppImage
  (cd "$STAGE/opt/typhon" && "$APP_SRC" --appimage-extract >/dev/null && rm -rf zalo && mv squashfs-root zalo)
  chmod -R a+rX "$STAGE/opt/typhon/zalo"
fi

# Biểu tượng Zalo chuẩn 512x512
if [ -f "$STAGE/opt/typhon/zalo/usr/share/icons/hicolor/512x512/apps/zalo.png" ]; then
  cp -a "$STAGE/opt/typhon/zalo/usr/share/icons/hicolor/512x512/apps/zalo.png" \
    "$STAGE/usr/share/icons/hicolor/512x512/apps/zalo.png"
fi

# Wrapper chính `zalo` (WMClass=Zalo khớp hoàn hảo với Typhon Dock & Dynamic Island Thread Grouping)
cat > "$STAGE/usr/bin/zalo" <<'EOF'
#!/usr/bin/env bash
export APPDIR="/opt/typhon/zalo"
exec "$APPDIR/AppRun" --no-sandbox --class=Zalo \
  --disable-features=GlobalShortcutsPortal,GlobalShortcutsPortalPreferredTrigger "$@"
EOF
chmod 0755 "$STAGE/usr/bin/zalo"

# Wrapper tài khoản thứ 2 `zalo-2` (Hỗ trợ chạy song song 2 tài khoản Zalo độc lập như trên máy gốc)
cat > "$STAGE/usr/bin/zalo-2" <<'EOF'
#!/usr/bin/env bash
export APPDIR="/opt/typhon/zalo"
export XDG_CONFIG_HOME="${HOME}/.config/zalo-2"
mkdir -p "$XDG_CONFIG_HOME"
exec "$APPDIR/AppRun" --no-sandbox --ozone-platform=x11 \
  --user-data-dir="$XDG_CONFIG_HOME/Zalo" --class=Zalo2 "$@"
EOF
chmod 0755 "$STAGE/usr/bin/zalo-2"

cat > "$STAGE/usr/share/applications/zalo.desktop" <<'EOF'
[Desktop Entry]
Name=Zalo
Comment=Ứng dụng nhắn tin & gọi điện Zalo cho Typhon Linux
Exec=/usr/bin/zalo %U
Terminal=false
StartupNotify=false
Type=Application
Icon=zalo
StartupWMClass=Zalo
MimeType=x-scheme-handler/zalo;
Categories=Network;InstantMessaging;
Actions=SecondAccount;

[Desktop Action SecondAccount]
Name=Mở Zalo 2 (Tài khoản thứ hai)
Exec=/usr/bin/zalo-2
EOF

cat > "$STAGE/usr/share/applications/zalo-2.desktop" <<'EOF'
[Desktop Entry]
Name=Zalo 2
Comment=Zalo tài khoản thứ hai chạy độc lập trên Typhon Linux
Exec=/usr/bin/zalo-2 %U
Terminal=false
StartupNotify=false
Type=Application
Icon=zalo
StartupWMClass=Zalo2
Categories=Network;InstantMessaging;
EOF

INSTALLED_KB="$(du -sk "$STAGE/opt" "$STAGE/usr" | awk '{s+=$1} END {print s}')"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: $PKG_NAME
Version: $VERSION
Section: net
Priority: optional
Architecture: amd64
Installed-Size: $INSTALLED_KB
Depends: libgtk-3-0t64 | libgtk-3-0, libnotify4, libnss3, libxss1, libxtst6, xdg-utils, libatspi2.0-0t64 | libatspi2.0-0, libasound2t64 | libasound2
Maintainer: Typhon Linux Maintainers <maintainers@typhonlinux.org>
Homepage: https://github.com/Love-or-tire/Typhon-Linux
Description: Zalo Desktop Messenger packaged natively for Typhon Linux
 Full working Zalo setup packaged directly from the reference Typhon Linux workstation,
 including Wayland/XWayland portal fixes, dual-account support (Zalo & Zalo 2),
 accurate Dock StartupWMClass mapping, and Dynamic Island per-conversation notification grouping.
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
chmod 0755 "$STAGE/DEBIAN/postinst"

echo "[2/4] Đang nén gói .deb bằng zstd tốc độ cao -> $DEB_FILE ..."
dpkg-deb --root-owner-group -Zxz -z3 -b "$STAGE" "$DEB_FILE"

echo "[3/4] Tạo mã băm SHA-256 & ký số GPG ..."
(cd "$OUT_DIR" && sha256sum "$(basename "$DEB_FILE")" > "$(basename "$DEB_FILE").sha256")
cat "$DEB_FILE.sha256"

if command -v gpg >/dev/null 2>&1 && gpg --list-secret-keys >/dev/null 2>&1; then
  if [ -n "$GPG_KEY_ID" ]; then
    gpg --batch --yes --armor --local-user "$GPG_KEY_ID" --detach-sign -o "$DEB_FILE.asc" "$DEB_FILE" && \
      echo "Đã ký GPG thành công: $DEB_FILE.asc" || echo "Bỏ qua ký GPG (khóa yêu cầu passphrase tương tác)."
  elif [ "$(gpg --list-secret-keys --with-colons 2>/dev/null | grep -c '^sec:')" -gt 0 ]; then
    gpg --batch --yes --armor --detach-sign -o "$DEB_FILE.asc" "$DEB_FILE" 2>/dev/null && \
      echo "Đã ký GPG thành công: $DEB_FILE.asc" || echo "Khóa GPG có đặt mật khẩu bảo vệ — ký khi phát hành bằng: gpg --armor --detach-sign $DEB_FILE"
  fi
fi

if [ "$UPLOAD_R2" -eq 1 ]; then
  echo "[4/4] Đang tải gói Zalo đã ký lên kho Cloudflare R2 (packages/zalo/) ..."
  : "${R2_BUCKET:?Cần đặt biến môi trường R2_BUCKET (ví dụ: typhon-linux-r2)}"
  if command -v wrangler >/dev/null 2>&1; then
    wrangler r2 object put "$R2_BUCKET/packages/zalo/$(basename "$DEB_FILE")" --file "$DEB_FILE"
    wrangler r2 object put "$R2_BUCKET/packages/zalo/$(basename "$DEB_FILE").sha256" --file "$DEB_FILE.sha256"
    [ -f "$DEB_FILE.asc" ] && wrangler r2 object put "$R2_BUCKET/packages/zalo/$(basename "$DEB_FILE").asc" --file "$DEB_FILE.asc"
  elif command -v aws >/dev/null 2>&1; then
    : "${R2_ENDPOINT_URL:?Cần đặt R2_ENDPOINT_URL (https://<account_id>.r2.cloudflarestorage.com)}"
    aws s3 cp "$DEB_FILE" "s3://$R2_BUCKET/packages/zalo/$(basename "$DEB_FILE")" --endpoint-url "$R2_ENDPOINT_URL"
    aws s3 cp "$DEB_FILE.sha256" "s3://$R2_BUCKET/packages/zalo/$(basename "$DEB_FILE").sha256" --endpoint-url "$R2_ENDPOINT_URL"
    [ -f "$DEB_FILE.asc" ] && aws s3 cp "$DEB_FILE.asc" "s3://$R2_BUCKET/packages/zalo/$(basename "$DEB_FILE").asc" --endpoint-url "$R2_ENDPOINT_URL"
  else
    echo "Cần cài đặt wrangler hoặc aws-cli để tải lên R2." >&2
    exit 1
  fi
  echo "Đã tải thành công lên Cloudflare R2!"
else
  echo "[4/4] Hoàn tất đóng gói cục bộ (truyền --upload-r2 để đồng bộ lên Cloudflare R2)."
fi
