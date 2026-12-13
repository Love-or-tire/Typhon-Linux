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

## ShareByHand: API cho trang Cài đặt

Dịch vụ `sharebyhand-d` (tên file cài đặt tạm giữ là `typhon-airdrop-byhand`) mở trên **session
bus**: tên `io.typhon.Share1`, đường dẫn `/io/typhon/Share1`, giao diện `io.typhon.Share1`.

| Thành viên | Kiểu | Ý nghĩa |
|---|---|---|
| `Enabled` | `b`, đọc và ghi | Bật, tắt chia sẻ |
| `RequirePairing`, `LanEnabled`, `DeviceName`, `InboxDir` | chỉ đọc | Cấu hình hiện tại |
| `Share(as items)` | `s` | Gửi một liên kết hoặc các tệp; `camera` là đang chờ cử chỉ, `ready` là điện thoại lấy được ngay |
| `ShareText(s text)` | `s` | Gửi đoạn văn bản dưới dạng tệp `.txt` |
| `ListDevices()` | `a(sst)` | Mã điện thoại, địa chỉ, giờ ghép (unix) |
| `ForgetDevice(s code)` | `u` | Xóa khóa của một điện thoại, trả số khóa đã xóa |
| `PendingPairing()` | `(ss)` | Địa chỉ và mã đang chờ duyệt, rỗng nếu không có |
| `AnswerPairing(s code, b allow)` | `b` | Duyệt hoặc từ chối yêu cầu đang chờ |
| `ListHistory(u limit)` | `a(tsst)` | Giờ, `received` hoặc `sent`, tên tệp, số byte; mới nhất trước |
| `ClearHistory()` | | Xóa lịch sử |

Menu chuột phải "ShareByHand" (`core/desktop/sharebyhand/`) gọi `typhon share`: phần mở rộng
Nautilus (cần `python3-nautilus`), script trong mục "Scripts" và mục "Mở bằng". Trình duyệt và đoạn
văn bản đang bôi đen chưa có mục menu. Khi máy không có phần camera, lựa chọn được đưa sẵn cho điện
thoại đã ghép mà không cần cử chỉ.

Ghép đôi vẫn do điện thoại khởi xướng; hộp thoại hỏi trên màn hình vẫn hiện. Các thuộc tính không
phát `PropertiesChanged` khi file cấu hình bị sửa ngoài D-Bus, nên trang Cài đặt cần đọc lại khi mở.
Tên `isle` và `AirDrop` còn trong giao thức với app điện thoại, giữ nguyên để không mất kết nối.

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

- `tyhelpd` (D-Bus `io.typhon.Help1`) và `typhon doctor`, `typhon fix` đang trùng chức năng. Nên giữ
  `tyhelpd` làm nơi chạy duy nhất và cho lệnh `typhon` gọi nó.
- `typhon update` chưa làm (`typhon-pkgd` chưa có lệnh cập nhật).
- Nguồn của `tyhelp-telemetry` (SEC2) chưa tìm thấy.
- Cài, gỡ thật qua PackageKit và Flatpak, và hộp thoại polkit: chưa thử, cần cài gói `.deb`.

## ShareByHand: mọi nơi, và island

- **PC → điện thoại**: menu chuột phải (Files), "Open With", Chrome, nút ShareByHand trên Shelf.
- **PC → PC**: khi trong mạng có máy Typhon khác, ShareByHand hỏi gửi tới đâu (`typhon share --pick`);
  `typhon peers` liệt kê máy, `typhon share --to <tên|IP>` gửi thẳng. Máy nhận hỏi ghép đôi ở lần đầu;
  khóa lưu ở `~/.config/typhon/sharebyhand-peers.tsv` (0600). Giao thức là giao thức điện thoại (HTTP thuần
  trong mạng nội bộ, không mã hóa).
- **Link**: URL, file `.url`/`.desktop`, đoạn chữ chỉ có link đều được gửi thành link (mở trên máy nhận).
- **Chrome**: `/usr/share/typhon/chrome/sharebyhand` (Load unpacked), host `io.typhon.sharebyhand` là `typhon`.
  Host chỉ nhận link http(s) và chữ, không bao giờ nhận tên file từ trang web.
- **Island**: nay là extension `sharebyhand@typhon.os` (dựa trên Isle, GPL-3.0-or-later). Schema
  `org.gnome.shell.extensions.isle` giữ nguyên để không mất cài đặt. Vẫn cần dịch vụ `isled`
  (`~/.local/bin/isled`, ngoài repo này): **đừng gỡ nó** khi gỡ app Dynamic Island cũ.
