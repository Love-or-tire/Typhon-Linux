# Bản 1.0.0 không còn logo Ubuntu

`debrand_iso.py` đọc ISO 1.0.0 gốc (SHA-256 `c26d1536…e4677`) và ghi ra một ISO mới:

- 69 hình logo Ubuntu (và logo Apple của bộ icon WhiteSur) thành logo Typhon, kèm hình nền mặc
  định, chữ lúc khởi động và màn hình đăng nhập.
- Ẩn hình nền cá đuối của Ubuntu 26.10 và thông báo Ubuntu Pro.
- Tắt các dịch vụ luôn báo lỗi (snap thiếu file, cloud-init, sssd…), bộ gửi báo cáo tự động
  của TyHelp và dịch vụ chia sẻ BLE chạy quyền root.

Không cần root và không sửa ISO gốc: mọi thay đổi nằm trong lớp `casper/zz-typhon-debrand.squashfs`.

```bash
python3 debrand_iso.py typhon-1.0.0-amd64.iso typhon-moi.iso   # khoảng 1 phút
python3 boot_check.py typhon-moi.iso /var/tmp/kiem-tra         # khởi động thử UEFI và BIOS
```

Chưa làm: gói phần mềm bên trong vẫn là của Ubuntu 26.10, file `ubuntu-*` giữ tên cũ vì chương
trình khác tìm theo tên đó. Phân vùng HFS+ cho máy Mac đời cũ bị bỏ.
