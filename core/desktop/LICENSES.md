# Giao diện desktop Typhon: nguồn gốc và giấy phép

Thư mục này chứa phần giao diện lấy ra từ `casper/filesystem.squashfs` của ISO
`typhon-1.0.0-amd64.iso`. Mọi file được chép nguyên byte, trừ hai extension đổi uuid (xem
mục "Đổi uuid" bên dưới).

## Cấu trúc

| Đường dẫn | Lấy từ (trong ISO) | Ghi chú |
|---|---|---|
| `extensions/<uuid>/` | `/usr/share/typhon/core/<module>/` | Tên thư mục là `uuid` trong `metadata.json`. Gói `typhon-desktop` (`core/packaging/typhon-desktop`) cài chúng vào `/usr/share/gnome-shell/extensions/` |
| `legacy/typhonCore.js` | `/usr/share/typhon/shell-overlay/org/gnome/shell/ui/typhonCore.js` | Chỉ để tham khảo, **không cài**. Đây là bộ nạp cũ qua `G_RESOURCE_OVERLAYS` |
| `themes/icons/Typhon-Crimson/` | `/usr/share/icons/Typhon-Crimson/` | Con trỏ chuột, `cursor-theme` trong `99-typhon-defaults.gschema.override` |
| `themes/themes/WhiteSur-Dark-red/` | `/usr/share/themes/WhiteSur-Dark-red/` | Theme shell, `user-theme name` trong `/etc/dconf/db/local.d/00-typhon-defaults` |
| `patches/ubuntu-dock-typhon.diff` | So bản trong `typhon-dock` với gói `gnome-shell-ubuntu-extensions 51.26.10.6ubuntu` | Thay đổi của Typhon trên Ubuntu Dock |
| `patches/user-theme-typhon.diff` | So `extension.js.orig` với `extension.js` trong `typhon-theme` | Thay đổi của Typhon trên User Themes |

Bảng ánh xạ module cũ sang uuid:

| Module trong ISO | uuid |
|---|---|
| `airdrop` | `isle@zickrian.github.io` |
| `typhon-blur` | `blur-my-shell@aunetx` |
| `typhon-desktop` | `ding@rastersoft.com` |
| `typhon-dock` | `typhon-dock@typhon.os` (trong ISO là `ubuntu-dock@ubuntu.com`) |
| `typhon-lamp` | `compiz-alike-magic-lamp-effect@hermes83.github.com` |
| `typhon-theme` | `typhon-user-theme@typhon.os` (trong ISO là `user-theme@gnome-shell-extensions.gcampax.github.com`) |
| `typhon-tiling` | `tiling-assistant@ubuntu.com` |
| `typhon-tray` | `ubuntu-appindicators@ubuntu.com` |
| `typhon-vitals` | `Vitals@CoreCoding.com` |

Những gì đã bỏ khi chép:

- `schemas/gschemas.compiled` của 5 extension (isle, blur-my-shell, magic lamp, user-theme,
  Vitals). File này sinh lại được từ `schemas/*.gschema.xml`. Khi cài phải chạy
  `glib-compile-schemas <extension>/schemas`.
- Không có file nào lớn hơn 1 MB trong các thư mục đã chép, nên không bỏ file nào vì kích thước.
- Các file `.mo` (bản dịch) và `resources.gresource` của blur-my-shell được giữ, vì ISO không
  kèm file nguồn `.po` hay `.xml` để sinh lại.

## Đổi uuid

Ubuntu cài sẵn `ubuntu-dock@ubuntu.com` (gói `gnome-shell-ubuntu-extensions`), còn
`user-theme@gnome-shell-extensions.gcampax.github.com` thuộc gói `gnome-shell-extensions`. Nếu gói
Typhon dùng cùng uuid thì dpkg báo trùng file với các gói đó. Vì vậy hai bản sửa của Typhon mang
uuid riêng: `typhon-dock@typhon.os` và `typhon-user-theme@typhon.os`.

- Phiên Ubuntu luôn nạp `ubuntu-dock@ubuntu.com` (khai báo trong `/usr/share/gnome-shell/modes/ubuntu.json`).
  `99-typhon-defaults.gschema.override` đưa nó vào `disabled-extensions`. Khoá này được ưu tiên hơn
  danh sách của phiên, nên chỉ còn một dock chạy.
- `typhon-dock` không có thư mục `schemas/`. Nó dùng schema `org.gnome.shell.extensions.dash-to-dock`
  của gói Ubuntu, nhờ vậy các giá trị mặc định trong `99-typhon-defaults.gschema.override` vẫn có hiệu lực.
- `ding`, `tiling-assistant` và `ubuntu-appindicators` giống từng byte với gói Ubuntu, nên gói
  `typhon-desktop` không cài chúng. Chúng chỉ nằm đây để đối chiếu.

## Extension

| uuid | Dự án gốc | Phiên bản | Giấy phép | Typhon đã sửa gì |
|---|---|---|---|---|
| `isle@zickrian.github.io` | [zickrian/isle](https://github.com/zickrian/isle) (Dynamic Island) | 1.7.2 | GPL-3.0-or-later (SPDX trong 72 file JS, toàn văn trong `LICENSE` lấy từ upstream). Phần mặt trợ lý lấy từ [bloub](https://github.com/jeremy-prt/bloub), MIT (`NOTICE-bloub.txt`). Icon lịch theo Lucide, ISC (`NOTICE-lucide.txt`) | Sửa nhiều: mô tả đổi thành "Typhon Dynamic Island & Share ByHand Core", gọi `/usr/local/bin/typhon-dynamic-settings` (`src/controller.js`), lưu thông báo (`src/notifications.js`), viên thuốc màu đỏ Typhon (`stylesheet.css`). Chưa so từng dòng với upstream |
| `blur-my-shell@aunetx` | [aunetx/blur-my-shell](https://github.com/aunetx/blur-my-shell) | 78 | GPL-3.0 (`LICENSE`) | Không thấy dấu vết sửa của Typhon. Chưa so với bản phát hành 78 của upstream |
| `ding@rastersoft.com` | [Desktop Icons NG](https://gitlab.com/rastersoft/desktop-icons-ng) | theo gói Ubuntu | GPL-3.0-or-later (header trong mã, toàn văn GPL-3.0 trong `COPYING` lấy từ upstream) | Không sửa. Giống từng byte với gói `gnome-shell-ubuntu-extensions` (kiểm bằng `md5sums` của dpkg) |
| `typhon-dock@typhon.os` | [Dash to Dock](https://micheleg.github.io/dash-to-dock/), bản Ubuntu Dock | 109 | GPL-2.0-or-later (`COPYING`) | Có sửa: `dash.js` (+3 dòng `clip_to_allocation: false`), `docking.js` (+4 dòng), `stylesheet.css` (6 dòng); đổi uuid và tên trong `metadata.json`, `appIcons.js` coi uuid mới như Ubuntu Dock. Xem `patches/ubuntu-dock-typhon.diff` |
| `compiz-alike-magic-lamp-effect@hermes83.github.com` | [hermes83/compiz-alike-magic-lamp-effect](https://github.com/hermes83/compiz-alike-magic-lamp-effect) | 25 | GPL-3.0 (`LICENSE`) | Không thấy dấu vết sửa. Chưa so với upstream |
| `typhon-user-theme@typhon.os` | [GNOME Shell Extensions](https://gitlab.gnome.org/GNOME/gnome-shell-extensions), User Themes | 78 (51.0) | GPL-2.0-or-later (`COPYING`). `macos_unifier.js` là code của Typhon, MIT (header SPDX, © 2026 Love-or-tire) | Có sửa: thêm `macos_unifier.js` (phóng to icon dock, bo góc cửa sổ, kiểu kính) và nạp nó trong `extension.js`. Giá trị mặc định của khoá `name` là `WhiteSur-Dark-red`, nên gói vẫn áp theme shell khi máy không có `/etc/dconf/db/local.d/00-typhon-defaults`. Xem `patches/user-theme-typhon.diff`. `extension.js.orig` là bản gốc. Đổi uuid và tên trong `metadata.json` |
| `tiling-assistant@ubuntu.com` | [Ubuntu Tiling Assistant](https://launchpad.net/ubuntu/+source/gnome-shell-extension-tiling-assistant) | 56 | GPL-2.0-or-later (header trong mã, toàn văn GPL-2.0 trong `LICENSE` lấy từ [Leleat/Tiling-Assistant](https://github.com/Leleat/Tiling-Assistant)) | Không sửa. Giống từng byte với gói `gnome-shell-ubuntu-extensions` |
| `ubuntu-appindicators@ubuntu.com` | [ubuntu/gnome-shell-extension-appindicator](https://github.com/ubuntu/gnome-shell-extension-appindicator) | theo gói Ubuntu | GPL-2.0-or-later (header trong mã, toàn văn GPL-2.0 trong `LICENSE` lấy từ upstream) | Không sửa. Giống từng byte với gói `gnome-shell-ubuntu-extensions` |
| `Vitals@CoreCoding.com` | [corecoding/Vitals](https://github.com/corecoding/Vitals) | 86 | GPL-2.0 (`LICENSE`). Cờ quốc gia trong `icons/flags/`: MIT (`flag-icons.LICENSE`) | Không thấy dấu vết sửa. Chưa so với upstream |

## Theme

| Theme | Dự án gốc | Giấy phép | Typhon đã sửa gì |
|---|---|---|---|
| `Typhon-Crimson` (con trỏ) | Tác phẩm gốc của chủ dự án (Love-or-tire). `index.theme` ghi "Con trỏ đỏ độc quyền Typhon (bỏ vòng xoay Ubuntu)", `Inherits=Adwaita` | MIT, © 2026 Love-or-tire (chủ dự án xác nhận là tác giả) | Toàn bộ là của Typhon. Không file con trỏ nào trùng với WhiteSur-cursors, DMZ, Adwaita, Yaru, redglass hay whiteglass trong ISO |
| `WhiteSur-Dark-red` (GTK và Shell) | [vinceliuice/WhiteSur-gtk-theme](https://github.com/vinceliuice/WhiteSur-gtk-theme) | MIT. Bản trong ISO không kèm file giấy phép; repo đã thêm `COPYING` lấy từ upstream (© 2021 WhiteSur Developers) | Có vẻ là bản dựng sẵn từ script cài của upstream (biến thể `-Dark`, màu `red`). Chưa so với upstream |

Không chép (dpkg ghi nhận là file của gói, theo `/var/lib/dpkg/info/*.list`):

- `Yaru-red-dark` (`gtk-theme`): gói `yaru-theme-gtk 26.10.3ubuntu`. Cài bằng apt.

Không chép, dù được tham chiếu:

- `WhiteSur-macOS` (`icon-theme` của 1.0.0): không thuộc gói nào, 8.471 mục (1.028 file thật, khoảng 14 MB).
  Từ 1.0.1 được thay bằng `WhiteSur-dark` dựng từ mã nguồn lúc build ISO (cảnh báo 1).
  Đây không phải WhiteSur gốc. Nó là bộ ảnh PNG icon ứng dụng bo góc kiểu macOS, có logo
  thương hiệu của bên thứ ba (Google Chrome, Zoom, Facebook, VLC, LibreOffice, Zalo, Claude...)
  và các icon `um-*` lấy từ ứng dụng trên máy người dựng (`um-zalo`, `um-hunchly-2`,
  `um-antigravity`, `um-com.anthropic.claude`). Xem phần cảnh báo bên dưới.

## Cảnh báo về giấy phép

1. **`WhiteSur-macOS`: đã xử lý.** Không phân phối bộ PNG này nữa. `build-typhon-iso.sh` xoá
   nó khỏi image và dựng icon từ mã nguồn
   [WhiteSur-icon-theme](https://github.com/vinceliuice/WhiteSur-icon-theme) (GPL-3.0), commit
   cố định, kiểm SHA-256, cài bằng `install.sh` của upstream. Theme dùng là `WhiteSur-dark`
   (`icon-theme` trong `99-typhon-defaults.gschema.override`). Toàn văn GPL-3.0 được cài vào
   `/usr/share/doc/whitesur-icon-theme/copyright`.
2. **`Typhon-Crimson`: đã xử lý.** Chủ dự án là tác giả hình vẽ và phát hành theo MIT
   (© 2026 Love-or-tire).
3. **`WhiteSur-Dark-red`: đã xử lý.** Đã thêm `COPYING` (MIT) của
   [WhiteSur-gtk-theme](https://github.com/vinceliuice/WhiteSur-gtk-theme) vào thư mục theme.
4. **Toàn văn GPL: đã xử lý.** Đã thêm file giấy phép lấy từ upstream: `LICENSE` (GPL-3.0) trong
   `isle@zickrian.github.io`, `COPYING` (GPL-3.0) trong `ding@rastersoft.com`, `LICENSE`
   (GPL-2.0) trong `tiling-assistant@ubuntu.com` và `ubuntu-appindicators@ubuntu.com`.
5. **`user-theme`: đã xử lý.** Header SPDX của `extension.js` đã được chép lại từ
   `extension.js.orig`. `macos_unifier.js` là code của Typhon, có header MIT
   (`SPDX-License-Identifier: MIT`, © 2026 Love-or-tire). MIT tương thích với GPL-2.0-or-later
   của extension.
6. Không thấy giấy phép nào cấm phân phối lại trong các extension đã chép. Mọi extension đều là
   GPL, nên phần Typhon sửa cũng phải công bố mã nguồn theo cùng giấy phép (thư mục này đáp ứng
   điều đó).
