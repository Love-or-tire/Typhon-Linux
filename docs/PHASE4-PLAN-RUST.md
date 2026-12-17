# Giai đoạn 4: kế hoạch Rust và đổi thương hiệu (CHỜ DUYỆT, chưa viết code Rust)

Bản chi tiết kiến trúc vẫn là `docs/RUST-PLAN.md`. Tài liệu này chỉ tóm tắt những gì cần chủ dự án duyệt.

## 1. Viết lại bằng Rust (theo thứ tự rủi ro thấp → cao)
| Thứ tự | Thành phần | Hiện tại | Đích | Ghi chú |
|---|---|---|---|---|
| 1 | CLI `typhon` | `services/typhon-cli` (đã có, Rust) | giữ | nối D-Bus client |
| 2 | Daemon `typhon-powerd` (CPU/RAM/nhiệt) | Rust đã có một phần | giữ, bỏ polling JS | phát tín hiệu D-Bus |
| 3 | Updater A/B | `typhon-updated` (Rust, đã kiểm chữ ký) | thêm `systemd-sysupdate` | xem `docs/IMMUTABLE-AB.md` |
| 4 | App store client | chỉ mục JSON | Rust đọc `index.json`, kiểm SHA-256/flatpak | `services/` mới |
| 5 | Island / Dynamic Island | GNOME extension JS | giữ JS vì nằm trong shell; chỉ tối ưu | Rust không thay được shell extension |
| 6 | Settings | `core/desktop/settings-panel` | giữ UI, lõi Rust qua D-Bus | |
| 7 | Driver/kernel module | — | **không làm ở đây** | cần Rust-for-Linux, đánh giá sau |

Quy tắc: mỗi crate có test, `cargo clippy -D warnings`, `cargo audit` (đã có trong `.github/workflows`).

## 2. Đổi thương hiệu khỏi Ubuntu
Số lượng tham chiếu Ubuntu trong repo hiện đo được: 61 file (không tính ảnh/lock). Nhóm cần đổi:
- **`os-release`, `lsb-release`, `issue`**: `NAME="Typhon Linux"`, `ID=typhon`, `ID_LIKE=debian`, `HOME_URL`, `VERSION_CODENAME`.
- **GRUB** (`/etc/default/grub`, `GRUB_DISTRIBUTOR`, thư mục `grub.d`), **Plymouth** theme, **GDM** logo/greeter, nhãn boot.
- **Gói**: `debian/control`, `debian/changelog`, `copyright` trong `core/packaging/typhon-desktop`, đổi tên `ubuntu-*`.
- **Extension mang tên ubuntu**: `tiling-assistant@ubuntu.com`, `ubuntu-appindicators@ubuntu.com`, `ubuntu.css` trong `typhon-dock`. Đây là mã của bên thứ ba (GPL). Tên `@ubuntu.com` là định danh UUID; đổi UUID phải kèm kiểm tra giấy phép và ghi `THIRD-PARTY.md`.
- **Chủ đề icon**: `Typhon-Crimson` đã đúng; kiểm các file `index.theme` còn sót.
- **Tài liệu** (`README`, `BUILD-ISO`, `survey.html`, `install.html`): đổi "Ubuntu" thành "Debian" khi nói về nền tảng, giữ ghi chú lịch sử.

Không đổi: các tên tác giả upstream trong `CREDITS.md` và giấy phép.

## 3. Điều cần chủ dự án quyết (không tự quyết)
1. Nền Debian (Typhon 2.0) có bắt đầu ngay sau 1.0.x không, hay giữ Ubuntu base đến khi có ảnh thử? (đề xuất: giữ Ubuntu base, đổi nhãn thương hiệu trước; chuyển nền sau).
2. Đổi UUID extension `@ubuntu.com` có làm không, hay giữ UUID và chỉ đổi tên hiển thị? (đề xuất: giữ UUID, đổi hiển thị).
3. Lịch: bắt đầu M1 Rust sau khi GĐ1–2 đạt trên máy thật.

## 4. Cổng duyệt
Sau khi chủ dự án duyệt file này: mới bắt đầu code Rust theo mục 1, bắt đầu với mục 1 (CLI) vì rủi ro thấp nhất.
