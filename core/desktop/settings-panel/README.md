# Trang "Typhon" trong Cài đặt (gnome-control-center 50.3)

Mã C (GPL-2.0-or-later) của trang Cài đặt Typhon. Nó chỉ gọi D-Bus: `io.typhon.Help1` (chẩn đoán,
sửa lỗi) và `io.typhon.Share1` (chia sẻ).

Cách dựng: chép thư mục này vào `panels/typhon/` trong mã nguồn gói Ubuntu, thêm `'typhon'` vào
`panels/meson.build`, khai báo `cc_typhon_panel_get_type` trong `shell/cc-panel-loader.c`, rồi build gói.
Cây mã đang dùng trên máy sandbox: `~/typhon-apps/gnome-control-center-50.3`.
