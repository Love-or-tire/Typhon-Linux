# Đưa tính năng vào app gốc (không tạo app riêng)

Cập nhật 13/12/2026. Theo yêu cầu của chủ dự án: không làm thêm cửa sổ `typhon-settings` hay
TyHelp mới. Logic nằm trong dịch vụ và lệnh viết bằng Rust, còn giao diện là app sẵn có.

## Ai gọi cái gì

| Tính năng | App gốc | Phần Rust | Trạng thái |
|---|---|---|---|
| Cài, gỡ Flatpak và apt | GNOME Software | `typhon-pkgd` (D-Bus `io.typhon.Packages1`) và lệnh `typhon` | Có gói `.deb`, chưa cài thử trên máy. GNOME Software dùng PackageKit và Flatpak sẵn, không cần gọi `typhon-pkgd` |
| Kiểm tra sức khỏe máy | Trợ giúp (Yelp), Cài đặt | `typhon doctor` | Lệnh đã test. Mục menu mới ở dạng nháp |
| Sửa mạng, gói, dịch vụ, dọn rác | Trợ giúp, Cài đặt | `typhon fix …` (root qua polkit `io.typhon.repair`) | Lệnh đã test, chưa chạy sửa thật |
| Bật, tắt gửi báo cáo lỗi | Cài đặt | `typhon telemetry on\|off\|status` | Lệnh đã test. Chưa có mục menu |
| Snapshot, khôi phục | Cài đặt | chưa có (đợt M4 trong `RUST-PLAN.md`) | Chưa làm |

Mục menu là "desktop action" (bấm chuột phải biểu tượng Trợ giúp hoặc Cài đặt), do công cụ nháp
`core/rust/tools/typhon-rebrand` tạo ra. Công cụ này **chưa chạy trên máy nào**. Trang riêng bên
trong Cài đặt cần vá `gnome-control-center` (viết bằng C), chưa làm.

## Script Python và shell còn lại

| File | Thay bằng | Được xóa khi |
|---|---|---|
| `core/build/tyhelp/tyhelp.py` | `typhon doctor`, `typhon fix` | menu mới chạy trên máy, script build thôi cài nó |
| `core/build/tyhelp/telemetry-toggle` và file policy | `typhon telemetry` | như trên |
| `core/build/app-center/*.py` | GNOME Software và `typhon` | GNOME Software thấy Flathub, script build thôi cài nó |
| `core/build/settings/typhon_island_settings.py` | trang tùy chọn của extension (GJS) | chưa làm |
| `core/share/typhon/airdrop-byhand/airdrop-cam.py` | giữ lại: MediaPipe chưa có bản Rust | |
| `core/window-frames/*.py`, `build.sh` | công cụ cho người phát triển, chưa viết lại | |
| `core/build/scripts/*.sh`, `scripts/typhon-flash-usb.sh` | `typhon-build` (đợt M2) | luồng build quyết định |

Chưa xóa file nào. Nhánh `archive/pre-rust-rewrite-20261213` giữ bản trước khi viết lại.

## Việc còn thiếu trong phần Rust

- `typhon update` chưa làm (`typhon-pkgd` chưa có lệnh cập nhật).
- Nguồn của `tyhelp-telemetry` (SEC2) chưa tìm thấy.
- Cài, gỡ thật qua PackageKit và Flatpak, và hộp thoại polkit: chưa thử, cần cài gói `.deb`.
