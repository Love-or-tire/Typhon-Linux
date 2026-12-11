# Typhon Desktop — prototype giao diện

Bản thử giao diện chạy trong trình duyệt, không cần cài gì. Dùng để chốt bố cục, màu, hiệu ứng trước khi đưa vào lõi desktop thật.

## Chạy thử

Mở `index.html` bằng trình duyệt, hoặc từ thư mục này:

```bash
python3 -m http.server 8080
# rồi mở http://localhost:8080/
```

Phím tắt khi thử:

| Phím | Tác dụng |
|---|---|
| `Super + I` / `Ctrl + I` | Mở/đóng Cài đặt |
| `Space` | Mở/đóng màn hình xác thực (mô phỏng) |
| `N` | Gửi một thông báo thử vào Dynamic Island |
| `P` | Hiện toast "đã chụp màn hình" |
| `Esc` | Đóng Cài đặt |

## Những gì đã làm

- **Không có logo hay biểu tượng thương hiệu.** Dock dùng hình nét đơn tự vẽ (SVG) để chỉ chức năng, không dùng logo của hãng nào.
- **Thanh menu và dock kiểu macOS:** kính mờ, nút đỏ là màu nhấn duy nhất.
- **Dynamic Island** dạng viên thuốc. Giữ tối đa 99 thông báo (chỉnh được), toast chụp màn hình tự ẩn sau 15 giây (chỉnh được).
- **Xác thực kiểu Face ID / Touch ID** chỉ là hoạt ảnh mô phỏng. Xem phần "Giới hạn" bên dưới.
- **Con trỏ chữ thập đỏ, đầu nhọn.** Khi máy bận, chữ thập xoay vòng. Có thể chọn đứng yên.
- **Bộ cài đặt riêng** lưu trong trình duyệt, xuất/nhập file `typhon-profile.json`. Mẫu nằm ở `profiles/typhon-default.json`.
- **Chế độ tiết kiệm pin:** tắt kính mờ và hiệu ứng, đồng hồ cập nhật mỗi 60 giây thay vì mỗi giây.

## Giới hạn (nói rõ để không hiểu nhầm)

1. **Đây là giao diện, không phải bảo mật.** Khuôn mặt và vân tay trong bản này là hoạt ảnh giả, ai cũng bấm được. Xác thực thật phải dùng PAM với `fprintd` (vân tay) hoặc `howdy` (khuôn mặt bằng camera hồng ngoại), do lõi hệ thống xử lý.
2. **Pin "trâu" không đến từ CSS.** Tiết kiệm pin thật cần cấu hình nguồn ở tầng hệ thống: `power-profiles-daemon` hoặc `TLP`, bật tickless, tắt thiết bị không dùng, và tần số CPU. Chế độ tiết kiệm trong trang chỉ giảm chi phí vẽ giao diện.
3. **Chạy file `.exe`** không thể làm bằng trang web. Phần này thuộc lõi (Wine/Proton và quét malware trước khi chạy), chưa có trong repo này.
4. **Hình nền:** phần `wallpaper` trong profile đang để trống. Ảnh `assets/typhon-desktop.png` có dock và biểu tượng nằm sẵn trong ảnh, nên cần một bản nền sạch trước khi dùng làm hình nền thật. Ảnh nền cũng là tài sản được BRANDING.md bảo lưu. Nếu bạn là người tạo nền này thì không vấn đề gì; nếu không, hãy dùng nền khác.
5. Con trỏ được vẽ bằng DOM, nên chỉ thấy trong trang này. Trên desktop thật cần thay bằng theme con trỏ X11/Wayland (`cursor theme`).
