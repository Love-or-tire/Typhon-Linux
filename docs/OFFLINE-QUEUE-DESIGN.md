# Thiết kế: hàng đợi offline và kết nối lại cho dịch vụ điều khiển

Trạng thái: bản nháp, 11/12/2026. Phạm vi: crate `services/typhon-offline-queue` (đã có, std only, 6 test) và cách dùng nó trong các dịch vụ D-Bus của Typhon (`typhon-pkgd`, `tyhelpd`, `typhon-powerd`). Không đụng `core/` ở bản này.

## 1. Vấn đề

Một dịch vụ điều khiển (UI gọi D-Bus, dịch vụ hệ thống thực thi) có thể mất bus khi:
- dịch vụ khởi động lại (crash, `systemctl restart`, cập nhật A/B);
- UI chạy trước khi dịch vụ sẵn sàng;
- bus phiên hoặc bus hệ thống bị gián đoạn lúc suspend/resume.

Lệnh người dùng gửi trong lúc mất kết nối không được mất âm thầm, cũng không được bị gửi lặp khi nối lại.

## 2. Quy tắc

1. **Lệnh được xếp hàng theo thứ tự gửi.** Khi nối lại, gửi theo đúng thứ tự.
2. **Hàng đợi có giới hạn.** `max_len` (mặc định 32) và `max_age` (mặc định 10 phút). Khi đầy, bỏ lệnh cũ nhất và báo cho người gọi qua `Outcome::Dropped`. Người gọi phải hiển thị thông báo, không được im lặng.
3. **Lỗi gửi không mất lệnh.** Lệnh gửi thất bại giữ ở đầu hàng đợi, tăng `attempts`, rồi thử lại sau backoff.
4. **Backoff tăng gấp đôi, có trần.** `base` 1 s, `max` 30 s. Thành công một lần thì reset về 0.
5. **Lệnh phải idempotent hoặc có khóa.** Vì lệnh có thể đã đến dịch vụ nhưng phản hồi bị mất, mỗi lệnh mang một `request_id` (UUID v4). Dịch vụ giữ `request_id` đã xử lý trong 5 phút và trả lại kết quả cũ nếu gặp lại. Đây là việc của dịch vụ, không của crate.
6. **Không lưu đĩa ở bản 0.1.** Hàng đợi chỉ ở RAM. Khởi động lại dịch vụ thì mất hàng đợi, và UI phải hiển thị lệnh chưa xong. Lưu bền vững là việc của bản sau, nếu cần.

## 3. Cách dùng

```text
Trạng thái: Disconnected ──on_connected()──▶ Connected
     ▲                                          │
     └────on_disconnected()/send_failed()───────┘
```

- Khi `Disconnected`: `enqueue(cmd, now)`, lên lịch `ReconnectIn(delay)` rồi kết nối lại.
- Khi `on_connected()` trả về lệnh đầu tiên: gửi nó, rồi gọi `flushed()` để lấy lệnh kế tiếp. Lỗi gửi thì gọi `send_failed()`.
- Gọi `expire(now)` định kỳ (ví dụ mỗi 30 s) để bỏ lệnh quá hạn.

## 4. Lớp D-Bus

- Giao diện dùng `zbus` (theo `docs/RUST-PLAN.md`): một proxy cho mỗi dịch vụ, sinh từ trait giống server.
- Kết nối lại theo `NameOwnerChanged` của bus. Dịch vụ đã lên lại thì không cần chờ backoff.
- Backoff chỉ áp dụng khi không có sự kiện tên bus. Mục đích là tránh vòng lặp nóng khi dịch vụ bị hỏng.
- Dùng `dbus-run-session` để test tích hợp: dịch vụ giả chạy trên bus phiên, test kill dịch vụ rồi kiểm tra hàng đợi được xả đúng thứ tự.

## 5. Backend gói (`typhon-pkgd`)

Backend là một trait với các hàm `install`, `remove`, `update`, `search`. Lệnh cài đặt qua hàng đợi là lệnh dài. Dịch vụ phải:
- trả về `request_id` ngay, rồi phát tín hiệu `Progress` và `Finished`;
- không giữ lệnh trong hàng đợi sau khi dịch vụ đã nhận. Hàng đợi chỉ chứa lệnh chưa được nhận.

Backend thật: flatpak (CLI hoặc libflatpak), PackageKit cho apt, AppImage. Test dùng `MockBackend`, không gọi `apt` thật trong CI.

## 6. Việc chưa làm

- Lưu bền vững hàng đợi (SQLite hoặc file JSON có fsync).
- Tích hợp `zbus` thật vào daemon. Crate hiện không có phụ thuộc ngoài.
- Test trên VM (`typhon-vmtest`): kill dịch vụ giữa lúc cài gói, boot lại, kiểm tra trạng thái.

## 7. Phạm vi

Crate chỉ là logic thuần. Không có I/O, không có thread, không có đồng hồ thật. Người gọi truyền `Instant` và `Duration`, nên test không phụ thuộc thời gian thực.
