# Giao diện kiểu macOS và lớp chặn quảng cáo: rà soát và sửa (Typhon 1.0.0)

Ngày rà soát: 2026-12-11. Máy rà soát chạy Windows, không có Linux. Mọi kết luận dưới đây dựa trên
file trong repo, file đọc trực tiếp từ `casper/filesystem.squashfs` của
`iso/typhon-1.0.0-amd64.iso`, hoặc lệnh đã chạy thật. Mục nào chưa kiểm chứng được thì ghi
"cần máy Linux".

## 1. Đã sửa trong repo

| File | Sửa gì | Lý do (bằng chứng) |
|---|---|---|
| `core/build/configs/95-typhon-adblock.json` | Đồng bộ với bản ISO thật đã ship, rồi sửa: tên ruleset uBOL `+badware` thành `+ublock-badware`, `+vnm-0` thành `+vie-1` (ABPVN), bỏ `+default` (bộ mặc định đã bật sẵn); thêm `disableFirstRunPage`, ghim icon uBOL lên thanh công cụ (`toolbar_pin`), `PrivacySandboxPromptEnabled=false` | Bản trong repo cũ hơn bản ISO (repo chỉ có 9 dòng; ISO có `ExtensionSettings`, `3rdparty`, DoH template...). Build lại từ repo sẽ làm mất các thiết lập đó. Tên ruleset đối chiếu với `ruleset-details.json` của uBOL: không có `badware`, `default`, `vnm-0`; tiếng Việt là `vie-1`. |
| `core/build/configs/99-typhon-adblock.conf` | Thêm `Domains=~.`, thêm 2 IP IPv6 của AdGuard DNS, đổi `FallbackDNS` từ Cloudflare (không lọc) sang AdGuard | Không có `~.`, systemd-resolved vẫn hỏi song song DNS của router do NetworkManager cấp (chính `/etc/systemd/resolved.conf` trong ISO ghi: "Parallel requests will be sent to per-link DNS servers"), nên quảng cáo có thể lọt qua. |
| `core/build/configs/99-typhon-defaults.gschema.override` | Thêm `enable-hot-corners=false`, `[org.gnome.mutter] center-new-windows=true` (cả bản `:ubuntu`), chú thích thứ tự nút đèn giao thông; thêm cảnh báo cạnh `enabled-extensions` | Giống macOS: không có góc nóng, cửa sổ mới mở giữa màn hình. Cảnh báo: xem mục 3.1. |
| `core/daemons/macos-power-daemon/src/main.rs` | (1) Nhận diện E-core thật từ `/sys/devices/cpu_atom/cpus`; CPU không lai (AMD, Intel đời cũ) thì không thu hẹp affinity nữa. (2) Khi không biết cửa sổ nào đang focus thì không "nap" app GUI nào, và trả lại các app đã ghim. (3) Chỉ bật lại `enable-animations` nếu chính daemon đã tắt nó. | (1) Code cũ: `e_core_start = if total_threads >= 8 { 4 } else { 0 }` coi CPU 4.. là E-core trên mọi máy. (2) Cửa sổ focus lấy từ dịch vụ D-Bus `dev.avifenesh.ComputerUseLinux.WindowControl` (dịch vụ ngoài, không có trên máy mới); thiếu nó thì `focused_pid = -1`, mọi app GUI kể cả app đang dùng bị đẩy sang nhóm CPU nền và timer slack 2–5 ms, gây giật. (3) Code cũ đặt `enable-animations true` mỗi lần cắm sạc, ghi đè lựa chọn "Reduce animation" của người dùng. |

Kiểm tra đã chạy:
- `95-typhon-adblock.json` là JSON hợp lệ (`python -c "import json; json.load(...)"` in `json ok`).
- `cargo check --target x86_64-unknown-linux-gnu`: **không chạy được** trên máy này. Có cargo 1.100.1 và target Linux, nhưng không có MSVC `link.exe`/Windows SDK, nên build script của `libc`, `serde`, `rustix`... không link được (lỗi "the msvc targets depend on the msvc linker but `link.exe` was not found"). Đã chạy `rustc --emit=metadata` riêng cho `main.rs`: chỉ có lỗi thiếu crate (zbus, libc, serde...), không có lỗi cú pháp; hàm mới `parse_cpu_list` được tách ra và typecheck sạch.

## 2. Chặn quảng cáo: thực tế hoạt động thế nào

Thứ đã ship trong ISO (đọc từ squashfs):
- `/etc/systemd/resolved.conf.d/99-typhon-adblock.conf`: AdGuard DNS qua DoT "opportunistic".
- `/etc/opt/chrome/policies/managed/95-typhon-adblock.json`: ép cài uBlock Origin Lite (`ddkjiahejlhfcafbddmgiahcphecmpfh`, đúng ID) và "Typhon Shield" (`ofkcoonppcpckdgenheaphkhbnbpajak`, tải từ `http://127.0.0.1:8787`, do `typhon-repo.service` phục vụ từ `/usr/share/typhon/repo`).
- `/usr/local/bin/typhon-adshield-update` (Rust, timer 12 giờ): tải `https://adguardteam.github.io/HostlistsRegistry/assets/filter_1.txt` rồi ghi dòng `0.0.0.0 ...` vào `/etc/hosts` giữa hai mốc `# === BEGIN/END TYPHON ADSHIELD AUTO ===`. Mã nguồn công cụ này **không có trong repo**.

Kết luận:
1. **DNS không chặn được quảng cáo chèn trong video YouTube.** Quảng cáo đó đi cùng tên miền với video (googlevideo.com, youtube.com). Chỉ extension trong trình duyệt làm được.
2. **uBOL là lớp chặn YouTube thực sự.** Manifest uBOL có `host_permissions: ["<all_urls>"]`, nên chế độ `complete` cấu hình qua policy dùng được khi ép cài. Khóa `defaultFiltering`, `rulesets`, `strictBlockMode`, `disableFirstRunPage` có trong `managed_storage.json` của uBOL. YouTube liên tục đổi cách chống chặn, nên hiệu quả trên YouTube phải thử thật, không bảo đảm 100%.
3. **Typhon Shield có lỗi** (file trong `/usr/share/typhon/repo/files/typhon-shield-ext/`; mã nguồn không có trong repo nên chưa sửa):
   - `anti_redirect.js` ghi đè `window.open` trong content script. Content script MV3 mặc định chạy ở "isolated world", nên trang web vẫn gọi `window.open` gốc. Chặn popunder **không có tác dụng**. Nếu chuyển sang `"world": "MAIN"` thì lại chặn mọi popup khác tên miền, làm hỏng đăng nhập kiểu "Sign in with Google". Đề nghị bỏ, để uBOL lo.
   - `yt_shield.js` chạy `setInterval(…, 350)` và một `MutationObserver` trên toàn bộ cây DOM, mỗi lần đổi là chạy `querySelectorAll`, ở mọi frame YouTube (`all_frames: true`). YouTube đổi DOM liên tục, nên tốn CPU và pin, lại trùng việc với uBOL. Đề nghị bỏ `setInterval`, debounce observer, hoặc bỏ hẳn phần chặn quảng cáo, chỉ giữ Share ByHand.
   - `auth_fx.js` chạy trên mọi trang và gửi POST tới `127.0.0.1:8787/api/auth-fx` mỗi lần gửi form có mật khẩu (không gửi mật khẩu). Chỉ là tín hiệu cục bộ, nhưng nên ghi rõ trong chính sách quyền riêng tư.
4. **`/etc/hosts` vài chục nghìn dòng** trùng việc với AdGuard DNS. Mỗi lần tra tên qua NSS `files`, glibc đọc tuần tự cả file. Đề nghị bỏ `typhon-adshield-update`, hoặc ghi danh sách vào file riêng mà resolved/dnsmasq đọc, đừng ghi vào `/etc/hosts`.
5. `SafeBrowsingProtectionLevel: 2` (Enhanced) gửi URL đang xem lên Google, ngược với việc tắt Privacy Sandbox. Đã giữ nguyên theo lựa chọn ban đầu. Muốn riêng tư hơn thì đổi thành `1`.

## 3. Giao diện kiểu macOS: phát hiện

### 3.1 Xung đột: hai bộ nạp cùng một extension (nghiêm trọng, cần quyết định)
- ISO 1.0.0 nạp các module giao diện bằng **TyphonCore**: `/etc/environment.d/90-typhon-core.conf` đặt `G_RESOURCE_OVERLAYS=/org/gnome/shell=/usr/share/typhon/shell-overlay/...`; `ui/main.js` trong overlay chỉ khác `main.js` gốc của GNOME Shell 51 (lấy từ `libshell-51.so`) đúng 2 dòng, là import và gọi `TyphonCore.init()`. `typhonCore.js` import trực tiếp `/usr/share/typhon/core/{typhon-theme, typhon-blur, typhon-dock, typhon-tray, typhon-tiling, typhon-desktop, typhon-lamp, airdrop}`.
- uuid các module đó (đọc từ metadata.json): `user-theme@…`, `blur-my-shell@aunetx`, `ubuntu-dock@ubuntu.com`, `ubuntu-appindicators@ubuntu.com`, `tiling-assistant@ubuntu.com`, `ding@rastersoft.com`, `compiz-alike-magic-lamp-effect@…`, `isle@zickrian.github.io`.
- Chế độ phiên `ubuntu` (`/usr/share/gnome-shell/modes/ubuntu.json`) **cũng tự bật** `ubuntu-dock`, `ubuntu-appindicators`, `ding`, `tiling-assistant` từ `/usr/share/gnome-shell/extensions`. Vậy dock, khay icon, icon desktop và tiling có thể đang chạy **2 bản**. `typhon-dock/extension.js` chỉ nhường cho `dash-to-dock@micxgx.gmail.com`, không nhường cho `ubuntu-dock`.
- Trong lượt sửa hiện tại, một tác tử khác đã thêm vào `build-typhon-iso.sh` bước chép mọi module trong `/usr/share/typhon/core` vào `/usr/share/gnome-shell/extensions/<uuid>`, và thêm `enabled-extensions` (isle, user-theme, blur-my-shell, magic lamp) vào override. Nếu TyphonCore vẫn chạy thì 4 extension này cũng sẽ chạy **2 lần** (hai MacOSWindowUnifier, hai Isle tranh tên D-Bus...).
- **Cần chọn một trong hai** (chưa tự sửa vì `typhonCore.js` không có trong repo và cần test trên máy thật):
  - A. Giữ TyphonCore: bỏ `enabled-extensions` khỏi override, không chép module sang `/usr/share/gnome-shell/extensions`, và thêm `disabled-extensions=['ubuntu-dock@ubuntu.com','ubuntu-appindicators@ubuntu.com','ding@rastersoft.com','tiling-assistant@ubuntu.com']`. Trong Shell 51, `disabled-extensions` thắng cả extension do chế độ phiên bật (đã đọc `_getEnabledExtensions()` trong `libshell-51.so`).
  - B. Bỏ TyphonCore (xóa `90-typhon-core.conf` và shell-overlay), dùng extension hệ thống như tác tử kia đã làm; thanh số liệu CPU/RAM trong `typhonCore.js` cần chuyển thành một extension riêng. Hướng này bền hơn: overlay thay **cả** `main.js` của Shell, nên khi `apt upgrade` nâng gnome-shell, `main.js` cũ đè lên bản mới và Shell có thể không lên (màn hình treo hoặc đen).

### 3.2 Hiệu năng trong `typhonCore.js` (nghi là nguồn giật ở lần boot thứ 2)
- 3 giây một lần, ngay trên luồng chính của compositor: `Gio.DBus.system.call_sync(...PowerProfiles...)` với timeout 500 ms (dòng 135–145), đọc đồng bộ 12 file thermal, duyệt `/sys/class/power_supply`, và `set_style` đệ quy lên mọi icon trong quick settings (dòng 195–205). Gọi D-Bus đồng bộ chặn cả khung hình. Nên đổi sang `call()` bất đồng bộ, hoặc nghe tín hiệu `PropertiesChanged`.
- `enforceRightPanelOrder()` ẩn mọi chỉ báo bên phải trừ `typhon-stats`, `keyboard`, `quickSettings`. Như vậy nó ẩn cả chỉ báo **đang ghi màn hình hoặc chia sẻ màn hình** và icon tray. Đây là vấn đề quyền riêng tư; nên giữ lại `screenRecording`, `screenSharing`, `dwellClick`, `a11y`.

### 3.3 Dịch vụ người dùng gây lặp lỗi
- `/etc/systemd/user/default.target.wants/ydotool.service` (ISO) chạy `/usr/bin/ydotoold` với `Restart=always`. Người dùng thường không có quyền mở `/dev/uinput`. CHECKPOINT.md (Đợt 7) đã ghi nó "crash loop 6 lần mỗi lần đăng nhập". Nên gỡ symlink này khi build.
- `/etc/systemd/user/isled.service` (ISO) có `WantedBy=graphical-session.target default.target`, `Type=dbus`, `StartLimitIntervalSec=0`, `RestartSec=2` và không có `RestartSteps`. Nếu nó chạy trước khi có phiên đồ họa thì sẽ khởi động lại vô hạn, 2 giây một lần. Bản trong repo (`core/config/systemd/user/isled.service`) đã đúng hơn: chỉ `graphical-session.target`, có `RestartSteps=8`/`RestartMaxDelaySec=60`.

### 3.4 Thanh tiêu đề, chủ đề, sáng/tối
- Thứ tự nút `close,minimize,maximize:` đã nhất quán ở: gschema override, dconf `/etc/dconf/db/local.d/00-typhon-defaults` (đã biên dịch, bản `local` có đủ chuỗi), `/etc/skel/.config/gtk-{3,4}.0/settings.ini`, và frame helper GTK4 (`core/window-frames/patched/main.c`, `meta-frame-header.c`).
- **Frame helper kiểu macOS và `mac-titlebars-guard` không có trong ISO.** Unit của chúng trỏ tới `%h/Projects/...` và `%h/.local/bin/...`; ISO chỉ có `/usr/libexec/mutter-x11-frames` gốc. Vì vậy app X11/XWayland (Chrome, Electron) trên máy mới dùng khung Mutter gốc: nút vẫn bên trái nhưng không có màu đèn giao thông. Muốn ship thì phải build `mutter-x11-frames-macos` và cài vào `/usr/libexec/typhon/`, rồi đổi đường dẫn unit (cần máy Linux có `libgtk-4-dev`).
- `mac-titlebars-guard` mở kết nối X11 thường trực. Trên GNOME 51 Wayland, việc này giữ XWayland chạy suốt phiên (tốn RAM và pin). Nên chỉ chạy khi `DISPLAY` đã có client X11.
- `/etc/skel/.config/gtk-{3,4}.0/settings.ini` có `gtk-application-prefer-dark-theme=1`: ép tối vĩnh viễn, nên app GTK3 không đổi khi người dùng chuyển sang giao diện sáng trong Settings. Nên bỏ dòng này và để `color-scheme` quyết định (file đến từ máy build qua rsync, không nằm trong repo).
- Font: ISO chỉ có Ubuntu Sans, Noto, Lato, Quicksand, DejaVu..., không có Inter hay font kiểu SF. Muốn chữ giống macOS hơn thì đóng gói Inter (OFL) rồi đặt `font-name='Inter 11'`. Chưa làm vì cần cài gói font.
- Theme shell `WhiteSur-Dark-red`, icon `WhiteSur-macOS` (`Inherits=Yaru-dark,Yaru,Adwaita,hicolor`), con trỏ `Typhon-Crimson` (`Inherits=Adwaita`) đều có trong `/usr/share/{themes,icons}` của ISO.

### 3.5 Daemon Rust: những điểm chưa sửa
- `macos-power-daemon` ghi `/proc/<pid>/timerslack_ns` của tiến trình khác. Kernel yêu cầu `CAP_SYS_NICE` cho việc này, mà daemon chạy dưới dạng user service, nên lệnh ghi nhiều khả năng **thất bại âm thầm**. Cần kiểm tra trên Linux: `cat /proc/<pid chrome>/timerslack_ns` sau khi daemon chạy.
- Daemon ghi đè `idle-delay`, `sleep-inactive-*`, `idle-dim` của người dùng mỗi lần đổi nguồn điện. Đây là hành vi theo thiết kế, nhưng sẽ xóa lựa chọn trong Settings.
- `AGENT_WORKER_COMMS` gồm `git`, `cargo`, `rustc`, `node`: các tiến trình này bị `nice 5` và dồn sang E-core ngay cả khi cắm sạc, nên build sẽ chậm.

## 4. Cần máy Linux để kiểm chứng

1. `cd core/daemons && cargo check --target x86_64-unknown-linux-gnu` (máy này thiếu linker MSVC), rồi `cargo build --release`.
2. DNS: `resolvectl status` phải thấy Global `DNS Domain: ~.`; `resolvectl query doubleclick.net` phải trả `0.0.0.0`/`::`. Bắt gói bằng `sudo tcpdump -ni any port 53` để chắc không còn truy vấn ra DNS của router.
3. Chrome: `chrome://policy` không báo lỗi; `chrome://extensions` có uBOL ở chế độ "Complete" với danh sách `vie-1`, `ublock-badware`; Typhon Shield cài được từ `127.0.0.1:8787` (cần `typhon-repo.service` chạy). Thử 5–10 video YouTube, có và không đăng nhập.
4. Shell: `journalctl --user -b | grep -E "TyphonCore|loading user theme"` và `gnome-extensions list --enabled`. Đếm số dock hoặc cửa sổ desktop (`pgrep -fc ding.js`) để xác nhận mục 3.1, rồi chọn hướng A hoặc B.
5. Hiệu năng: so `top -p $(pgrep -x gnome-shell)` trước và sau khi tắt `initTopbarStats`; xem `journalctl --user -u ydotool -u isled -b` có lặp khởi động lại không.
6. Sau khi build lại ISO: `gsettings get org.gnome.mutter center-new-windows` ra `true`, `gsettings get org.gnome.desktop.interface enable-hot-corners` ra `false` với user mới.

## Quyết định (10/12/2026)
Chọn **hướng B**: bỏ TyphonCore (overlay `main.js`), các module giao diện chạy như extension thật, cài vào `/usr/local/share/gnome-shell/extensions` để thắng bản cùng uuid của Ubuntu và không bị `apt upgrade` ghi đè. Thanh số liệu CPU/RAM dùng `Vitals@CoreCoding.com`. Đã gỡ `ydotool` khỏi phiên người dùng và bỏ ép giao diện tối trong skel. Cần test trên máy thật.
