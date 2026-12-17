# Kho app Typhon trên Cloudflare (thiết kế + pipeline)

## Hai loại nội dung
1. **Nhị phân trên R2 (≤ 10 GB miễn phí)**: ISO mới nhất + bản OTA (giữ 3 bản gần nhất), gói Typhon tự làm
   (island, settings, theme, tiện ích lõi) và **chỉ duy nhất Zalo** (đóng `.deb`/Flatpak từ máy này, ký GPG).
2. **Chỉ mục, không lưu file**: `store/apps-manifest.yaml` (nguồn, do người duyệt) → `store/index.json`
   (sinh tự động: phiên bản mới nhất, URL gốc chính thức, SHA-256). Đồng bộ lên R2 `index/index.json`.

## Pipeline
- `.github/workflows/app-index.yml`: cron hằng ngày chạy `scripts/app-index/build-index.py`, mở **PR** khi chỉ mục đổi (không tự đẩy vào main).
- Khi PR gộp vào main, bước `publish` đẩy `index.json` lên R2 (cần secret `R2_*`, **chưa có**).
- `scripts/r2-prune.sh`: giữ N bản ISO/OTA mới nhất trên R2.
- Mã băm: GitHub Releases dùng trường `digest` của API (sha256 do GitHub tính). Flathub: cài bằng `flatpak` nên tính toàn vẹn là commit ostree có chữ ký của Flathub, ghi `verify: flatpak-ostree`. Trang chủ upstream: bắt buộc khai `sha256` thủ công hoặc CI tải về tính (kích thước giới hạn).
- Mục nào không lấy được hash thì **bị loại khỏi chỉ mục** và báo trong PR, không đoán.

## Cần chủ dự án
Secret R2 (`R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`, `R2_BUCKET`), tạo bucket, khoá GPG ký gói Zalo. Gói Zalo phải đóng từ máy Ubuntu (đang offline) và kiểm giấy phép phân phối lại của Zalo trước khi đưa lên kho công khai.
