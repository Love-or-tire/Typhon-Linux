# Giai đoạn 1–2: sổ tay chạy trên máy Ubuntu (sandbox)

Trạng thái 17/12/2026: máy Ubuntu **offline** lúc viết. Mọi bước "TRÊN MÁY" chưa chạy. File này là
sổ tay: chạy lần lượt, mỗi bước có lệnh kiểm tra, **đạt rồi mới sang bước sau**.

## Quy tắc an toàn (trước mọi thứ)
1. `sudo scripts/phase/00-backup-config.sh` (PAM, GDM, GNOME, dconf, keyring, fprintd, unit systemd). Ghi lại thư mục backup.
2. Mở sẵn một TTY (Ctrl+Alt+F3) đã đăng nhập root và một phiên song song. Mọi thay đổi PAM thử trong phiên song song bằng `sudo -k; sudo true` và đăng nhập TTY mới, chưa đạt thì khôi phục bằng `scripts/phase/00-restore-config.sh`.
3. Mật khẩu sudo không lưu và không ghi vào repo hay log.
4. `scripts/phase/claude-defaults.sh` đặt model haiku/effort low vào `~/.claude` (lưu bản cũ `*.typhon-bak-*`).

## GĐ1 — theo mục của yêu cầu
| # | Việc | Chẩn đoán (TRÊN MÁY) | Hướng sửa | Kiểm tra đạt |
|---|---|---|---|---|
| 1a | Bỏ dock/đồng hồ Ubuntu | `gnome-extensions list`, `dpkg -l \| grep -i dock`, `dconf read /org/gnome/shell/enabled-extensions` | Gỡ gói `gnome-shell-extension-ubuntu-dock`, tắt `ubuntu-appindicators` nếu thừa; thay bằng thành phần Typhon nhúng vào gói `typhon-system` (extension đặt ở `/usr/share/gnome-shell/extensions`, bật mặc định qua schema override `90_typhon.gschema.override`, không cài tay) | Đăng nhập mới: không còn dock cũ, island hiện |
| 1b | Icon `unknown` trên dock | `grep -L StartupWMClass /usr/share/applications/*.desktop`; `gsettings get org.gnome.shell favorite-apps`; `xprop WM_CLASS` / `gdbus` của cửa sổ | Thêm `StartupWMClass` đúng; bỏ mục ghim trỏ `.desktop` không tồn tại | Dock không còn icon `unknown` sau reboot |
| 1c | Dock trồi lên sau đăng nhập | Đọc `autohide`/`intellihide` lúc session khởi tạo, so với thứ tự nạp extension | Đặt trạng thái ẩn ngay trong `enable()` trước khi hiện, không đợi tín hiệu `startup-complete` | 10/10 lần đăng nhập dock tự tuột |
| 1d | Magnification + Genie | Đo FPS bằng `gnome-shell` looking glass / `GNOME_SHELL_SLOWDOWN` | Đường cong cosin liền mạch, hit-area cố định theo kích thước gốc (chống lệch vùng bấm); Genie dùng `Clutter.DeformEffect`/shader hút về toạ độ icon từ `Shell.App` actor | Minimize/restore đúng vị trí icon |
| 1e | 3 nút traffic lights, hover, split nút xanh, fullscreen | Mã sẵn ở `core/window-frames/` (patch mutter) và `README.md` ở đó | Màu `#FF5F56/#FFBD2E/#27C93F`, 12px, gap 8px; xám khi mất focus; hover 3 ký tự, trong fullscreen vàng xám + xanh hiện mũi tên vào trong; menu kính mờ tiling ở nút xanh | Chụp ảnh so với macOS ở GTK3, GTK4, Qt, Electron, Chrome |
| 1f | Fullscreen che top bar + island, trượt hạ khi chạm mép | Hành vi hiện tại của `Main.panel` khi `fullscreen` | Dùng `Main.layoutManager` tracked-chrome: trong fullscreen đặt `panel.y = -height`, vùng kích hoạt 1px mép trên, trượt xuống 150ms, ẩn lại khi chuột rời | Fullscreen YouTube: không thấy pin/Wi-Fi; chạm mép thấy |
| 2 | `Super+.` không hiện emoji | `gsettings get org.freedesktop.ibus.panel.emoji hotkey`; `ibus version`; `pgrep ibus-daemon`; `gnome-characters` đã gỡ | Emoji picker của GNOME 4x nằm trong ibus: cài lại `ibus` + `gnome-shell` bật input source; `gsettings set org.freedesktop.ibus.panel.emoji hotkey "['<Super>period']"`; nếu thiếu thì nhúng picker vào island | Super+. mở bảng, chọn emoji dán được vào GTK, Chrome |
| 3 | Share ByHand → Dynamic Island | `rg -n "Share ByHand\|sharebyhand" core services` | Đổi tên hiển thị thành Dynamic Island; Share ByHand là tính năng con. D-Bus `io.typhon.Share1` giữ nguyên | Không còn chuỗi "Share ByHand" làm tên thanh |
| 4 | Gom thông báo | Đọc `Main.messageTray` source/`notification.source.app` | Khoá nhóm: app thường = `app_id`; app nhắn tin (Zalo, Messenger, Telegram, Discord) = `(app_id, thread_key)`; thread_key lấy từ hint `x-typhon-thread` hoặc tiêu đề; 1 icon ngoài + mũi tên, bên trong chỉ cột nội dung | Gửi `notify-send -a zalo` 2 nhóm → 2 cụm |
| 5 | Lag mở khóa, Face ID tích xanh, vân tay | `systemd-analyze blame`, `journalctl -b -u gdm -u fprintd -u gnome-keyring -p warning`, `grep -R fprintd /etc/pam.d` | Thời gian chờ `pam_fprintd` (`timeout=`), `gnome-keyring` mở khoá bằng `pam_gnome_keyring`, bỏ chặn main loop khi unlock; sửa PAM **chỉ trong phiên song song** | Mở khóa < 1.5 s; tích xanh hiện đúng lúc |
| 6 | Gợi ý tìm kiếm Chrome | Chrome policy `SearchSuggestEnabled`, `/etc/opt/chrome/policies/managed` | Bật suggest, giữ lịch sử, không chặn mạng | Gõ vào omnibox hiện gợi ý ngay |
| 7 | Menu chuột phải kính mờ + Share ByHand | GTK `gtk.css` (`popover.background.menu`), Nautilus script | CSS blur/bo 10–12px/hairline; thêm `Share ByHand` qua `nautilus-python` hoặc `~/.local/share/nautilus/scripts`; mục ảnh: Mở, Mở bằng, Sao chép, Xoay, Đặt hình nền, Thuộc tính | Chuột phải ảnh có đủ mục |
| 8 | File Office → Word/Excel/PowerPoint Electron | `xdg-mime query default <mime>` | Ghi `.desktop` có `Exec=… %U` và `MimeType` cho doc/docx/xls/xlsx/csv/ppt/pptx, `xdg-mime default …` cho từng MIME | `xdg-open a.docx` mở đúng app |

## GĐ2
1. Đo: `systemd-analyze blame`, `critical-chain`, `systemd-analyze --user blame`, `top`, `sensors`.
2. Dịch vụ không cần: chuyển sang `socket activation`/disable. **Danh sách không được tắt**: NetworkManager, wireplumber/pipewire, fprintd, gdm, bluetooth, accounts-daemon, polkit, cups nếu có máy in.
3. Widget CPU/RAM/nhiệt độ: một daemon `typhon-powerd` phát tín hiệu D-Bus mỗi 2 s khi island đang mở, 10 s khi không (không polling riêng trong JS).
4. Dọn máy: **liệt kê rồi mới xoá** (`apt autoremove -s`, `du -xh --max-depth=2 ~ \| sort -h`, `fdupes -r`); không đụng `~/Documents`, repo, `typhon-backup`.
5. Hình nền: xoá `/usr/share/backgrounds/*` và metadata XML của Ubuntu; thêm ~10 ảnh vào `/usr/share/backgrounds/typhon/` + `/usr/share/gnome-background-properties/typhon.xml`. **Ảnh phải do Typhon tự làm** (chốt: không dùng gì của Ubuntu; không sao chép hình macOS).
6. Kiểm tra cuối GĐ1–2: bảng checklist của sổ tay này đánh dấu đủ, chụp ảnh lưu `docs/qa/`.

## Cổng chuyển giai đoạn
Chỉ sang GĐ3 khi: backup có, mỗi dòng bảng GĐ1 đạt, `journalctl -b -p err` không có lỗi mới do Typhon, đăng nhập 10 lần liên tiếp bình thường.
