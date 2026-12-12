# Gói `typhon-desktop`

Gói Debian cài phần giao diện desktop của Typhon vào `/usr`. Trước đây phần này chỉ nằm trong
thư mục home của máy dựng ISO.

## Gói cài gì

| Nguồn trong repo | Cài vào |
|---|---|
| `core/desktop/extensions/<uuid>/` (6 extension, xem `EXTENSIONS` trong `debian/rules`) | `/usr/share/gnome-shell/extensions/<uuid>/`, schema được biên dịch sẵn trong từng thư mục |
| `core/desktop/themes/icons/Typhon-Crimson/` | `/usr/share/icons/Typhon-Crimson/` |
| `core/desktop/themes/themes/WhiteSur-Dark-red/` | `/usr/share/themes/WhiteSur-Dark-red/` |
| `core/build/configs/99-typhon-defaults.gschema.override` | `/usr/share/glib-2.0/schemas/`. Trigger của glib tự biên dịch lại schema |
| `core/rust/daemons`: `macos-power-daemon`, `mac-titlebars-guard` | `/usr/libexec/typhon/` |
| `core/rust/services`: `typhon-airdrop-byhand`, `tyhelp-core`, `typhon-pkg-engine` | `/usr/libexec/typhon/` |
| `core/window-frames/patched/` (C, GTK4) | `/usr/libexec/typhon/mutter-x11-frames-macos` |
| `core/config/systemd/user/`: `mac-power-optimizer`, `mac-titlebars`, `mac-titlebars-frame`, `airdrop-byhand` | `/usr/lib/systemd/user/` |

Cả bốn unit được bật cho mọi người dùng (`graphical-session.target`). ShareByHand
(`airdrop-byhand.service`) bật sẵn theo quyết định của chủ dự án. Máy khác trong mạng LAN phải
ghép đôi (người dùng xác nhận trên màn hình) và gửi pair key thì mới gửi được file
(`require_pairing` trong `typhon-airdrop-byhand`, mục SEC1 trong `docs/RUST-PLAN.md`). Người dùng
tắt bằng `systemctl --user disable --now airdrop-byhand`.

Không cài:

- `ding`, `tiling-assistant`, `ubuntu-appindicators`: giống từng byte với gói Ubuntu, nên dùng luôn gói Ubuntu.
- `isled`, `typhon-airdropd`, `typhon-power-guard` và unit của chúng (`isled`, `isle-airshare`,
  `power-guard`): repo chưa có mã nguồn của ba chương trình này.
- Icon theme `WhiteSur-dark` (`icon-theme` trong override): gói Debian không được tải gì lúc build, nên
  `core/build/scripts/build-typhon-iso.sh` dựng nó từ WhiteSur-icon-theme (commit cố định, kiểm SHA-256).
  Cài gói lên máy không có theme này thì GNOME dùng icon mặc định.

## Vì sao đổi uuid của dock và User Themes

Ubuntu đã có `ubuntu-dock@ubuntu.com` (gói `gnome-shell-ubuntu-extensions`). Còn
`user-theme@gnome-shell-extensions.gcampax.github.com` thuộc gói `gnome-shell-extensions`. Có hai
cách để cài bản sửa của Typhon:

1. **`dpkg-divert` bản của Ubuntu.** Divert chỉ làm được trên từng file. Dock có khoảng 30 file, và
   danh sách này đổi theo từng phiên bản Ubuntu. Bỏ sót một file là extension bị trộn hai bản.
2. **Đổi uuid** thành `typhon-dock@typhon.os` và `typhon-user-theme@typhon.os`. Gói Typhon
   không đụng tới file nào của Ubuntu, và cập nhật của Ubuntu không ghi đè bản của Typhon.

Gói chọn cách 2. Hệ quả:

- Phiên Ubuntu luôn nạp `ubuntu-dock@ubuntu.com`. File override đưa uuid này vào
  `disabled-extensions`, và khoá này được ưu tiên hơn danh sách của phiên. Vì vậy chỉ một dock chạy.
- `typhon-dock` dùng schema `org.gnome.shell.extensions.dash-to-dock` của gói Ubuntu. Do đó gói
  phụ thuộc `gnome-shell-ubuntu-extensions` (Ubuntu 25.04 trở đi) hoặc
  `gnome-shell-extension-ubuntu-dock` (bản cũ hơn).
- `appIcons.js` của dock được sửa để coi uuid mới như Ubuntu Dock (không bật menu bằng nhấn giữ).

## Dựng gói

Cần Ubuntu (hoặc Debian) có Rust 1.87 trở lên, vì `zbus` 5 đòi hỏi phiên bản này.

```bash
sudo apt-get install debhelper libxcb1-dev pkg-config libglib2.0-bin libglib2.0-dev \
  libgtk-4-dev gsettings-desktop-schemas-dev libx11-dev libxfixes-dev libxi-dev
cd core/packaging/typhon-desktop
dpkg-buildpackage -us -uc -b        # Rust của distro đủ mới
dpkg-buildpackage -us -uc -b -d     # Rust cài bằng rustup (bỏ kiểm tra gói cargo/rustc)
```

Gói nằm ở `core/packaging/typhon-desktop_1.0.1_<arch>.deb`. Muốn bỏ phần khung cửa sổ GTK4 (không
cần `libgtk-4-dev`) thì thêm `--build-profiles=pkg.typhon-desktop.noframes`.

`debian/rules` lấy mã nguồn từ thư mục gốc của repo (ba cấp trên `debian/`). Vì vậy chỉ dựng được
gói nhị phân (`-b`). Gói nguồn của riêng thư mục này sẽ thiếu mã.

Để dựng ISO có gói này:

```bash
sudo TYPHON_DESKTOP_DEB=core/packaging/typhon-desktop_1.0.1_amd64.deb core/build/scripts/build-typhon-iso.sh
```

CI (`.github/workflows/typhon-desktop.yml`) dựng gói, chạy lintian, cài thử và tải `.deb` lên
dưới dạng artifact.
