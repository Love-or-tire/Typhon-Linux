# Kế hoạch xây lại Typhon bằng Rust

Trạng thái: bản nháp 1 · 11/12/2026 · người viết: Claude, theo quyết định của chủ dự án.
Phạm vi: từ bản 1.0.0 (Ubuntu 26.10 + GNOME) tới Typhon 2.0 trên nền Debian.

Mọi đường dẫn dưới đây tính từ gốc repo (`src/`). Bản sao lưu chỉ đọc nằm ở
`build-src/.gemini/antigravity/scratch/` và được ghi là `scratch/…`. Những gì chưa kiểm
chứng được đều ghi "cần xác minh".

Số dòng trích dẫn trong code là của commit `f9b7e4b` (HEAD của nhánh
`fix/bot-and-flash-scripts`). Lúc viết, working tree đang có một thay đổi chưa commit ở
`core/build/rust-core/typhon-airdrop-byhand/src/main.rs` (+482/−81 dòng). Thay đổi này thêm
`require_pairing` và pair key, và nay đã được commit (`1456599`). SEC1 đã được xử lý một phần
(xem bảng SEC1). Bảng mục 1.3 vẫn mô tả code trước bản vá đó.

## Trạng thái 13/12/2026

| Phần | Tình trạng | Còn lại |
|---|---|---|
| `typhon-pkgd`, lệnh `typhon` (install/remove/search/list/info/update/doctor/fix/telemetry/share) | Xong code và test; gói `typhon-pkgd` build được | Chủ máy cài gói (sudo) rồi thử thật |
| `tyhelpd`, `tyhelp-report`, `typhon-powerd` | Đã cài trên máy; gói `typhon-system` build được | Gỡ daemon pin cũ (`macos-power-daemon`) |
| `sharebyhand-d`, D-Bus `io.typhon.Share1` | Đang chạy trên máy | TLS khi ghép đôi; thử với điện thoại và PC thứ hai |
| Trang Typhon trong Cài đặt | Đã nối `Help1` và `Share1`; mã ở `core/desktop/settings-panel` | Chủ máy cài bản build mới |
| `sharebyhand-cam` (nhận cử chỉ, thay `airdrop-cam.py`) | Viết xong, test đạt; RAM ~50 MB so với ~186 MB | Thử bằng tay thật (`--watch`), rồi cho daemon dùng và bỏ venv Python |
| Island | Là extension `sharebyhand@typhon.os` (JS) | Vẫn cần `isled` (ngoài repo) |
| `typhon-updated` (manifest có ký) | Kiểm chữ ký và SHA256, có test; chưa tự cài gì | Chủ dự án tạo khóa và ký manifest (`RELEASE-KEY.md`) |
| `typhon-timevault` | Hoãn | Thiết kế dùng btrfs, máy này ext4 |
| `typhon-center`, giao diện TyHelp gtk4 | Bỏ: tính năng đi vào app gốc (`REAL-APPS.md`) | |

**Máy thử**: chủ dự án cho phép sửa và test trực tiếp trên máy Ubuntu hiện tại, không cần máy ảo.

---

## Điều chỉnh ngày 13/12/2026 (thay cho lịch ở mục 9 và 11)

Chủ dự án quyết định: **máy Ubuntu 26.04 đang dùng là sandbox**. Sửa và thử trực tiếp trên máy
này, không chờ dựng ISO. Mục 1–8 và 10 vẫn đúng về thiết kế.

### Quy tắc làm việc

- Mỗi thành phần xong là thử ngay trên máy này, và phải có lệnh hoàn tác.
- Việc cần quyền root được gom vào một script. Chủ dự án tự gõ mật khẩu trong terminal. Không
  ghi mật khẩu vào file, commit hay tin nhắn.
- Không đụng phân vùng Windows (BitLocker) và USB Typhon. Thay đổi liên quan boot phải giữ
  `/etc/default/grub.d/99-typhon-efi.cfg` (khoá thư mục `EFI/ubuntu`).
- Kiểm thử: `cargo test`, `clippy -D warnings`, rồi chạy thật trên máy. Extension GNOME thử
  trước bằng `gnome-shell --headless`.

### Đã xong

| Việc | Tình trạng |
|---|---|
| M1: workspace chung, lint, gói `typhon-desktop`, SEC1, SEC4 | Xong. SEC2 còn thiếu mã nguồn `tyhelp-telemetry` |
| M2: `typhon-build`, `typhon-vmtest` | Có mã. Chạy hằng đêm để sau |
| Giao diện 1.0.0 trên máy này, sửa lỗi GNOME 50 | Xong |
| `tyhelpd`, `tyhelp-report`, `typhon-powerd` | Có crate và test. **Chưa cài vào máy, giao diện chưa nối** |

### Thứ tự tiếp theo

| Đợt | Nội dung | Đạt khi (trên máy này) |
|---|---|---|
| A | Cài `tyhelpd` và `typhon-powerd` thay bản cũ (một script sudo, có hoàn tác) | Chẩn đoán qua D-Bus chạy, sửa lỗi hỏi quyền đúng, không còn hai daemon pin |
| B | `typhon-pkgd` + CLI `typhon` | `typhon install` và `remove` một app Flathub và `htop` sạch |
| C | `typhon-center` và giao diện TyHelp bằng gtk4-rs, bỏ Python | Đủ tính năng như bản Python |
| D | `sharebyhand-d` (ghép đôi + TLS), AppImage, Windows | Máy chưa ghép đôi bị từ chối |
| E | `typhon-updated` (manifest có ký), `typhon-settings` | Cập nhật thử tự kiểm chữ ký. `Super + I` tìm được cài đặt |

### Hoãn

- ISO và test cài đặt trong VM: làm lại khi có bản muốn phát hành.
- `typhon-timevault`: cần btrfs, máy này dùng ext4. Viết sau, thử trong VM.
- Chuyển nền sang Debian và A/B (D1, U1 giai đoạn 2): phải cài lại máy, ổ đang chung với
  Windows. Chỉ làm khi chủ dự án quyết định.
- Waydroid, PAM bằng Rust, Rust-for-Linux.

---

## 0. Tóm tắt một trang

- **Giữ kernel Linux.** Typhon không viết kernel riêng. Hiện tại Typhon **không có dòng code
  nào trong kernel**. Rust-for-Linux chỉ dùng khi có nhu cầu cụ thể, và việc đầu tiên là dùng
  lại driver Rust có sẵn ở upstream (ví dụ Binder cho Waydroid). Typhon không tự viết module.
- **Viết lại userspace của Typhon bằng Rust.** Tức là các thành phần Typhon tự làm: trình
  quản lý gói, Typhon Center, TyHelp, ShareByHand, cài đặt, OTA, ảnh chụp hệ thống, công cụ
  build. **Không** viết lại systemd, GNOME Shell, Mutter, NetworkManager hay apt. Thay chúng
  không đem lại gì cho người dùng, và hai người không thể bảo trì nổi.
- **Tương thích kho ứng dụng có sẵn**: Flathub (chính), apt Debian/Ubuntu qua PackageKit,
  AppImage, Waydroid cho ứng dụng Android, Wine/Proton/Bottles cho `.exe`, Snap là tùy chọn và
  tắt mặc định.
- **Việc gấp nhất không phải Rust.** Lỗi của 1.0.0 đến từ cách build ISO: script rsync nguyên
  máy đang chạy (`core/build/scripts/build-typhon-iso.sh:28-47`). Vì vậy tháng đầu tiên phải
  làm cho bản build tái lập được và có test boot tự động. Viết lại Rust làm sau.
- **Khối lượng thật**: khoảng **95 người-tuần**. Với hai người (chủ dự án kiểm thử trên máy
  thật, Claude viết code và test), đó là **18–20 tháng** tới 2.0. Bản 1.1 có lõi Rust thay
  Python ra được trong khoảng **4 tháng**.

---

## 1. Hiện trạng (đã đọc code, có trích dẫn)

### 1.1 Phần đã viết bằng Rust

| Crate | File | Dòng | Làm gì | Nhận xét |
|---|---|---|---|---|
| `typhon-pkg-engine` | `core/build/rust-core/typhon-pkg-engine/src/main.rs` | 878 | CLI `search/install/remove/run-exe`; danh mục app viết cứng (`curated_apps`, dòng 24); gọi `apt-cache`, `dpkg-query`, `flatpak`, `wine` qua `Command` | Cài apt bằng `pkexec bash -c "apt-get … {package}"` (dòng 693, 765). `sanitize_pkg_name` (569-574) vẫn cho qua tên bắt đầu bằng `-` |
| `tyhelp-core` | `core/build/rust-core/tyhelp-core/src/main.rs` | 202 | `diagnose` (pin, đĩa, RAM), `repair <packages|network|services|cleanup|full-auto>` | Mỗi thao tác sửa là một `pkexec bash -c` (dòng 162, 166, 174, 179) |
| `typhon-airdrop-byhand` | `core/build/rust-core/typhon-airdrop-byhand/src/main.rs` | 785 | HTTP tự viết ở cổng 5890, UDP 5891, đánh thức camera điện thoại qua `adb`, clipboard qua `wl-paste`/`wl-copy` | Nghe trên `0.0.0.0` (dòng 780). Các route `/api/upload` và `/api/open-url` (597-640) **không xác thực** |
| `typhon-bootgen` | `core/build/rust-core/typhon-bootgen/src/main.rs` | 468 | Sinh khung hình Plymouth (Dijkstra trên mặt nạ logo) | Công cụ lúc build, không chạy trên máy người dùng |
| `macos-power-daemon` | `core/daemons/macos-power-daemon/src/main.rs` | 708 | Lắng nghe D-Bus (zbus 5), đổi power profile, nice/affinity cho app chạy nền | Danh sách tiến trình viết cứng theo máy của tác giả (`GUI_APP_COMMS` dòng 14, `AGENT_WORKER_COMMS` dòng 30) |
| `mac-titlebars-guard` | `core/daemons/mac-titlebars-guard/src/main.rs` | 319 | Dùng x11rb để bật khung cửa sổ X11 kiểu macOS | 6 khối `unsafe` (libc pipe/poll/signal) |
| (bản sao lưu) `airdropd.rs`, `power_guard.rs` | `scratch/typhon-daemons/src/` | 616 + 109 | Bản cũ hơn của ShareByHand và power guard | `power_guard.rs:28` tìm tiến trình theo tên `katz`/`antigravity`/`claude`, tức là gắn với máy cá nhân |

Kiểm tra kiểu trên Windows (chạy ngày 11/12/2026):
- `cargo check --target x86_64-unknown-linux-gnu` trong `core/build/rust-core` → **thành công**
  (cả 4 crate không có dependency).
- Cùng lệnh trong `core/daemons` → **thất bại** khi build script của `libc`/`proc-macro2` cần
  linker của host: `error: linker 'link.exe' not found`. Máy chưa cài Visual Studio Build Tools.
  Đây là giới hạn của máy, không phải lỗi code. CI Linux sẽ thay cho việc này (mục 7).

### 1.2 Phần còn là Python, shell, JS hoặc C

| Thành phần | File | Dòng |
|---|---|---|
| Typhon Center (GTK4 + libadwaita qua PyGObject) | `core/build/app-center/typhon_center.py` | 581 |
| Cầu gọi Rust | `core/build/app-center/rust_bridge.py` (gọi binary `typhon-pkg-engine`, nhận JSON) | 105 |
| Client Flathub + tạo icon squircle (PIL) | `core/build/app-center/flathub_client.py` | 164 |
| Danh mục và trình cài bản Python (trùng chức năng với bản Rust) | `catalog.py`, `installer.py` | 332 + 126 |
| TyHelp UI | `core/build/tyhelp/tyhelp.py` | 272 |
| Bật/tắt telemetry | `core/build/tyhelp/telemetry-toggle` (sh, gọi qua polkit) | 24 |
| Cài đặt Island/ShareByHand | `core/build/settings/typhon_island_settings.py` | 321 |
| Nhận cử chỉ tay (MediaPipe) | `core/share/typhon/airdrop-byhand/airdrop-cam.py`, `scratch/isle-airshare/airdrop-cam.py` | 115 |
| Dynamic Island (extension GNOME Shell, GJS) | `scratch/ubuntu-macos/dot3b/*.js` | ~9 900 |
| Khung cửa sổ X11 (vá từ Mutter, GPL-2.0+) | `core/window-frames/` | C |
| PAM vân tay + mật khẩu song song | `scratch/ubuntu-macos/dot3b/pam_touchid_sudo.c` | C |
| Build ISO | `core/build/scripts/build-typhon-iso.sh` | 451 |
| Test QEMU (chỉ mở máy ảo, không kiểm tra gì) | `core/build/scripts/test-typhon-qemu.sh` | 20 |

`installer.py` và `catalog.py` không được `typhon_center.py` dùng nữa. File này chỉ import
`rust_bridge` (`typhon_center.py:22`). Có thể xóa ngay.

### 1.3 Những gì README hứa mà code chưa có

| Lời hứa (README) | Thực tế trong code |
|---|---|
| "Unified `typhon` Rust CLI: install, remove, search, run, update, doctor, fix, info" (`README.md:91`) | Chưa có binary `typhon`. Có hai binary riêng là `typhon-pkg-engine` (`search/install/remove/run-exe`, `main.rs:849-878`) và `tyhelp-core` (`diagnose/repair`). Chưa có `update` hay `info` |
| ".exe với quét mã độc tự động trước khi chạy" (`README.md:90`) | `cmd_run_exe` (`typhon-pkg-engine/src/main.rs:781-847`) gọi thẳng `wine`. Grep `clamscan|clamav|malware` trong `core/` và `scratch/` không ra kết quả nào |
| ".exe chạy trong hộp cát" (`typhon-pkg-engine/src/main.rs:813` in ra "Cô lập hoàn toàn WINEPREFIX") | `WINEPREFIX` chỉ là thư mục cấu hình. Wine vẫn đọc ghi được toàn bộ `$HOME` (ổ `Z:`), nên đây **không phải** sandbox |
| "ShareByHand… per-device `pair_key` isolation" (`README.md:92`) | Grep `pair_key` trong `typhon-airdrop-byhand` và `scratch/isle-airshare` không ra kết quả. Server không xác thực |
| OTA (`manifest.json`, `README.md:124`) | Mới có metadata, `"published": false` (`manifest.json:6`). Chưa có trình cập nhật |

### 1.4 Vì sao 1.0.0 hỏng: nguyên nhân nằm ở khâu build

Các sự cố đã biết từ lần chạy live 1.0.0 (ghi trong phiên làm việc trước, repo chưa lưu log):
24 unit `snap-*.mount` FAILED, socket `sssd` lỗi phụ thuộc, `grub-initrd-fallback` lỗi, máy ảo
treo ở logo Plymouth cho tới khi thêm `plymouth.enable=0`, lần boot USB thật thiếu bộ app trên
desktop, lần boot thứ hai thì đơ/lag.

Đối chiếu với code và ISO (đọc `casper/filesystem.squashfs` của
`iso/typhon-1.0.0-amd64.iso` bằng PySquashfsImage):

1. **ISO là bản chụp máy dev.** Script `build-typhon-iso.sh:28-47` chạy `rsync -aHAX /` và loại
   `/home/*` và `/snap/*`. Snap mount unit vẫn còn trong `/etc` trong khi `/snap` thì rỗng,
   khớp với 24 unit lỗi. `core/build-info/snaps.txt` liệt kê 17 snap của máy dev. Script hiện
   đã thêm bước xóa unit (`build-typhon-iso.sh:270-271`), nhưng đó là vá ngọn.
2. **Phần giao diện macOS nằm trong `$HOME` của máy dev nên không lên ISO.** Mọi unit trong
   `core/config/systemd/user/*.service` (9 file) chạy `ExecStart=%h/.local/bin/…`. Trong ISO,
   `/etc/skel/.local/bin/isled` **không tồn tại**. `/etc/skel/.local/share/gnome-shell/extensions`
   **không tồn tại**. `/usr/share/gnome-shell/extensions` chỉ có 8 extension mặc định của Ubuntu
   (ding, ubuntu-dock, tiling-assistant…), không có Isle, blur-my-shell hay user-theme chứa
   `macos_unifier.js` (`scratch/ubuntu-macos/CHECKPOINT.md:40-41`).
   `/etc/skel/.config/systemd/user/` chỉ bật đúng một dịch vụ là `airdrop-byhand.service`.
   **Giả thuyết** (chưa thử lại trên máy thật): đây là lý do "bộ app/giao diện bị thiếu trên
   desktop". Icon theme `WhiteSur-macOS` và các file `.desktop` (`typhon-center`, `tyhelp`,
   `typhon-facebook`, `google-chrome`) **thì có** trong `/usr/share`.
3. **Telemetry bật sẵn.** Trong ISO, `/etc/typhon/telemetry.conf` có `enabled = true` kèm
   endpoint `https://typhon-telemetry.love-or-tire.workers.dev/report`, và
   `timers.target.wants/tyhelp-telemetry.timer` được bật (`OnBootSec=3min`). Mã nguồn của
   binary `/usr/local/bin/tyhelp-telemetry` **không có** trong repo lẫn bản sao lưu.
4. **Kernel tùy biến ký bằng MOK riêng của máy dev.** `core/build-info/boot.txt:2,13` và
   `kernels.txt:27` có `linux-image-7.3.1-macos` (HZ=300, RCU_LAZY, PREEMPT), được ký bằng
   MOK của máy dev (`CHECKPOINT.md:60-63,80`). Kernel ký bằng khóa này không phân phối cho
   người khác được nếu họ bật Secure Boot. Cần xác minh ISO đang boot kernel nào.

Kết luận: **cách build phải sửa trước khi viết lại bất kỳ thứ gì bằng Rust.** Viết lại sang
Rust mà vẫn rsync máy dev thì sẽ lặp lại đúng các lỗi này.

---

## 2. Mục tiêu

1. **Bản build tái lập được**: ISO được dựng từ danh sách gói cộng với các gói `.deb` của
   Typhon. Không chụp máy dev nữa. Hai lần build từ cùng commit cho ra cùng danh sách gói.
2. **Lõi Typhon bằng Rust**: mọi dịch vụ và ứng dụng Typhon tự làm đều là crate Rust trong một
   workspace, nói chuyện với nhau qua D-Bus (`zbus`). Python chỉ còn lại ở nhận dạng cử chỉ
   cho tới khi có cách thay tương đương (mục 4, dòng ShareByHand).
3. **Cài được app từ hệ khác**: Flathub, apt, AppImage, Android (Waydroid), Windows
   (Wine/Proton/Bottles). Snap là tùy chọn. Tất cả đi qua **một** dịch vụ `typhon-pkgd` và
   **một** CLI `typhon`, đúng như README hứa.
4. **Không bao giờ hỏng máy người dùng**: ảnh chụp trước mỗi thay đổi hệ thống, cập nhật
   nguyên khối A/B có tự quay lại bản cũ, TyHelp sửa lỗi bằng thao tác có tên rõ ràng.
5. **Giữ trải nghiệm đã hứa** (`README.md:89-94`): giao diện kiểu macOS, phím `Super + I`,
   Dynamic Island, ShareByHand, AdBlock Chrome, đa ngôn ngữ.
6. **Nền riêng lâu dài trên Debian** thay cho Ubuntu.

## 3. Ngoài phạm vi (không làm)

- **Kernel riêng hay fork kernel.** Dùng kernel của distro, đã ký sẵn cho Secure Boot. Kernel
  tùy biến `7.3.1-macos` chỉ là thử nghiệm trên máy dev, không đưa vào bản phát hành.
- **Viết lại init.** Giữ systemd. Phần Typhon thêm vào chỉ là unit và helper bằng Rust.
- **Compositor hay shell riêng.** Giữ GNOME Shell và Mutter. Extension GNOME Shell bắt buộc
  phải viết bằng GJS, nên Dynamic Island (~9 900 dòng JS) **giữ JS**. Chỉ dịch vụ backend của
  nó (`isled`) là ứng viên chuyển sang Rust. Tự viết shell trên smithay/cosmic-comp là việc của
  nhiều người trong nhiều năm, nằm ngoài sức hai người.
- **Trình quản lý gói riêng hay định dạng gói riêng.** Typhon dùng lại apt, PackageKit,
  libflatpak và Waydroid. Không phát minh kho gói mới.
- **Ứng dụng Android cho ShareByHand** (phía điện thoại) không nằm trong kế hoạch này. Cần một
  kế hoạch riêng (Kotlin, hoặc Rust qua NDK).
- **Thay `window-frames/`** (C vá từ Mutter, GPL-2.0+). Giữ nguyên cho tới khi bỏ được đường X11.

---

## 4. Kiến trúc đích

```
┌──────────────────────────────── Giao diện (phiên người dùng) ─────────────────────────────────┐
│ typhon-center    typhon-settings    tyhelp    sharebyhand-ui      GNOME Shell + extension (GJS)│
│ (gtk4-rs + libadwaita-rs; relm4 nếu cần)       │                  Dynamic Island, dock, genie  │
│        │               │             │         │                          │                    │
│        └───────────────┴─────────────┴─────────┴──── D-Bus phiên ─────────┘                    │
│  typhon (CLI) ──┐                    io.typhon.Share1   io.typhon.Island1 (isled-rs)           │
└─────────────────┼───────────────────────────────────────────────────────────────────────────────┘
                  │ D-Bus hệ thống (zbus), mỗi hành động có quyền polkit riêng
┌─────────────────▼──────────────────── Dịch vụ hệ thống (Rust) ─────────────────────────────────┐
│ typhon-pkgd       io.typhon.Packages1  ─┬─ backend flatpak : libflatpak (hoặc CLI flatpak)      │
│                                          ├─ backend apt     : PackageKit (org.freedesktop.PK)   │
│                                          ├─ backend appimage: tải, kiểm tra, tích hợp .desktop  │
│                                          ├─ backend android : waydroid (CLI / socket)           │
│                                          ├─ backend windows : Bottles (Flatpak) / Wine+bwrap    │
│                                          └─ backend snap    : snapd REST (tắt mặc định)         │
│ typhon-updated    io.typhon.Update1    ── systemd-sysupdate (A/B) · xác minh chữ ký             │
│ typhon-timevault  io.typhon.Snapshots1 ── snapper / btrfs (ảnh chụp kiểu Time Machine)          │
│ tyhelpd           io.typhon.Help1      ── chẩn đoán + sửa theo hành động có tên                 │
│ typhon-powerd     io.typhon.Power1     ── power-profiles-daemon, nice/affinity (thay 2 daemon)  │
│ typhon-bootcheck  (oneshot)            ── đánh dấu boot tốt → sysupdate giữ bản mới             │
└─────────────────┬───────────────────────────────────────────────────────────────────────────────┘
                  │ systemd · polkit · AppArmor · xdg-desktop-portal · PipeWire · NetworkManager
┌─────────────────▼──────────────────── Kernel Linux (của distro, đã ký) ────────────────────────┐
│  Driver upstream. Rust-for-Linux: chỉ bật driver Rust upstream khi cần (vd. Binder cho Waydroid)│
│  Module Rust riêng của Typhon: KHÔNG có trong 2.0. Chỉ có spike nghiên cứu (mục 5, dòng K1).    │
└─────────────────────────────────────────────────────────────────────────────────────────────────┘
Lúc build (không chạy trên máy người dùng): typhon-build (Rust) → mmdebstrap/mkosi → ảnh + .deb
                                            typhon-bootgen (giữ nguyên)
```

Nguyên tắc kiến trúc:
- **UI không bao giờ chạy root.** UI gọi D-Bus. Dịch vụ kiểm tra polkit theo từng hành động
  (`io.typhon.packages.install`, `…remove`, `…repair.network`…). Bỏ hẳn kiểu `pkexec bash -c`.
- **Thư viện dùng chung**: crate `typhon-dbus` chứa interface (proxy và server sinh từ cùng một
  trait `zbus`), crate `typhon-common` chứa config, log (`tracing`), i18n (`fluent` hoặc
  `gettext-rs`, cần chọn).
- **Một workspace**: gộp `core/daemons` và `core/build/rust-core` thành `core/rust/` với
  `Cargo.lock` chung, `rust-toolchain.toml` cố định phiên bản, `cargo-deny` kiểm tra license
  và lỗ hổng.
- **Đóng gói**: mỗi crate ra một gói `.deb` bằng `cargo-deb`, cài vào `/usr/bin`,
  `/usr/libexec/typhon`, `/usr/lib/systemd/{system,user}`. **Không bao giờ** cài vào `%h/.local`.
- **Chọn bộ UI**: dùng **gtk4-rs + libadwaita-rs**, không dùng iced. Lý do: Typhon Center và
  TyHelp hiện đã là GTK4/libadwaita (`typhon_center.py:17-19`, `tyhelp.py:14-16`), theme GTK
  kiểu macOS đã làm xong (`scratch/ubuntu-macos/CHECKPOINT.md`, đợt 2), và GNOME portal/theme
  áp dụng thẳng. iced thì phải tự vẽ lại toàn bộ theme.

---

## 5. Bảng thành phần

Ưu tiên: P0 = chặn bản phát hành tiếp theo · P1 = cần cho 2.0 · P2 = nên có · P3 = nghiên cứu.
Công sức tính bằng người-tuần (pw), gồm cả viết test và đóng gói. Chưa gồm thời gian chờ phần
cứng.

| # | Thành phần | Hiện tại (file) | Crate Rust đích | Ưu tiên | Công (pw) |
|---|---|---|---|---|---|
| B1 | Build ảnh tái lập | `core/build/scripts/build-typhon-iso.sh` (rsync máy dev, dòng 28-47) | `typhon-build` (điều phối mmdebstrap/mkosi, sinh ISO + manifest + SHA256 + chữ ký) | **P0** | 6 |
| B2 | Đóng gói phần giao diện macOS vào `/usr` | `core/config/systemd/user/*.service` (`%h/.local/bin`), extension nằm ở `$HOME` của máy dev | gói `typhon-desktop` (deb: extension, theme, unit người dùng trong `/usr/lib/systemd/user`) | **P0** | 2 |
| B3 | Boot an toàn | Plymouth treo trong VM, `grub.cfg` trong `build-typhon-iso.sh:335-360` | `typhon-bootcheck` + mục GRUB dự phòng sinh tự động | **P0** | 2 |
| T1 | Hạ tầng test (QEMU + ảnh chụp màn hình) | `core/build/scripts/test-typhon-qemu.sh` (chỉ mở VM) | `typhon-vmtest` (QMP + so khớp ảnh) | **P0** | 4 |
| P1 | Dịch vụ gói | `typhon-pkg-engine/src/main.rs` (878 dòng, `pkexec bash -c`) | `typhon-pkgd` (D-Bus hệ thống, backend flatpak + PackageKit) | **P0** | 6 |
| P2 | CLI hợp nhất | chưa có (README:91) | `typhon` (`install/remove/search/run/update/doctor/fix/info`, chỉ là client D-Bus) | **P0** | 2 |
| P3 | Typhon Center | `typhon_center.py` + `rust_bridge.py` + `flathub_client.py` (850 dòng) | `typhon-center` (gtk4-rs). Danh mục lấy từ AppStream thay cho danh sách viết cứng | **P0** | 8 |
| P4 | AppImage | chưa có | backend `appimage` trong `typhon-pkgd` (tích hợp `.desktop`, kiểm chữ ký nếu có, cập nhật bằng zsync) | P1 | 2 |
| P5 | Android qua Waydroid | chưa có | backend `android` (cài `.apk`, tạo `.desktop`), bật Binder | P1 | 4 |
| P6 | Windows `.exe` | `cmd_run_exe` (`main.rs:781-847`, không cô lập) | backend `windows`: mặc định Bottles (Flatpak, có sandbox). Đường Wine trực tiếp bọc `bwrap`. Quét ClamAV tùy chọn | P1 | 3 |
| P7 | Snap (tùy chọn) | snapd của Ubuntu, 24 unit lỗi | backend `snap` qua REST socket của snapd, **tắt mặc định** | P3 | 1 |
| H1 | TyHelp | `tyhelp-core` (202) + `tyhelp.py` (272) + `telemetry-toggle` (sh) | `tyhelpd` (D-Bus, mỗi lệnh sửa một hành động polkit) + `tyhelp` (gtk4-rs) + thư viện `tyhelp-core` | **P0** | 5 |
| H2 | Báo lỗi tự động | `/usr/local/bin/tyhelp-telemetry` (**không có mã nguồn**), bật sẵn trong ISO | `tyhelp-report`: tắt mặc định, hỏi ở lần chạy đầu, xem trước nội dung gửi đi | **P0** | 2 |
| U1 | OTA / cập nhật | chưa có, chỉ có `manifest.json` | `typhon-updated` (giai đoạn 1: snapshot rồi apt. Giai đoạn 2: systemd-sysupdate A/B) | P1 | 8 |
| S1 | Ảnh chụp hệ thống | Timeshift cài tay trên máy dev (`CHECKPOINT.md:12,18`) | `typhon-timevault` (snapper/btrfs) + trang trong Settings | P1 | 4 |
| X1 | ShareByHand: dịch vụ | `typhon-airdrop-byhand` (785 dòng, HTTP không xác thực, `0.0.0.0:5890`) | `sharebyhand-d` (ghép đôi + mutual TLS bằng rustls, khám phá qua mDNS, hỏi trước khi nhận) | **P0** cho phần bảo mật · P1 cho bản viết lại | 8 |
| X2 | ShareByHand: nhận cử chỉ | `airdrop-cam.py` (MediaPipe, venv Python) | giai đoạn 1: giữ Python, gọi qua D-Bus. Giai đoạn 2: chạy model bằng `ort`/`tract` trong Rust | P2 | 4 |
| C1 | Cài đặt (có ô tìm kiếm kiểu Windows) | GNOME Control Center + `typhon_island_settings.py` (321 dòng) | `typhon-settings` (gtk4-rs). Các trang của Typhon + chỉ mục tìm kiếm trỏ sang các panel của GNOME | P1 | 10 |
| W1 | Dịch vụ điện năng | `macos-power-daemon` (708) + `power_guard.rs` (109), tên tiến trình viết cứng | `typhon-powerd` (gộp hai bản, quy tắc đọc từ file cấu hình) | P2 | 2 |
| W2 | Khung cửa sổ X11 | `mac-titlebars-guard` (Rust) + `window-frames/` (C, GPL) | giữ nguyên, chỉ đóng gói. Bỏ khi app không còn chạy XWayland | P3 | 1 |
| I1 | Backend Dynamic Island | `isled` (bên thứ ba, BusName `io.github.zickrian.isle.Daemon`, `core/config/systemd/user/isled.service:11`) | đóng gói trước (B2). Viết lại thành `isled-rs` chỉ khi license và bảo trì đòi hỏi | P2 | 3 |
| A1 | PAM vân tay + mật khẩu | `pam_touchid_sudo.c` | `pam-typhon-touch` (Rust, `cdylib`) | P2 | 3 |
| D1 | Chuyển nền sang Debian | Ubuntu 26.10 (`core/build/configs/os-release`: `ID_LIKE="ubuntu debian"`) | cấu hình `typhon-build` cho Debian + kho apt `repo.typhon…` của riêng Typhon | P1 | 8 |
| K1 | Rust-for-Linux | không có | spike: build một module Rust ngoài cây trên kernel Debian, ký MOK trong VM. **Không phát hành** | P3 | 2 |
| G1 | Dùng chung (D-Bus, i18n, log, CI) | — | `typhon-dbus`, `typhon-common`, workflow GitHub Actions | **P0** | 4 |
| — | Giữ nguyên | `typhon-bootgen` (công cụ build), cấu hình AdBlock (`core/build/configs/95-typhon-adblock.json`, `99-typhon-adblock.conf`) | — | — | 0 |
| | **Tổng** | | | | **≈ 96** |

Ghi chú về các lựa chọn kỹ thuật (đều cần xác minh lúc bắt đầu, chưa kiểm ở đây):
- **Flatpak**: dùng binding `libflatpak` cho Rust nếu crate đủ chín (cần đánh giá). Nếu chưa,
  giữ cách gọi CLI `flatpak --user` như hiện nay (`main.rs:700-720`), đọc tiến độ qua stdout.
  Dữ liệu danh mục lấy từ AppStream (Flathub có sẵn), thay cho Flathub API kèm cache tự viết
  trong `flathub_client.py:90-152`.
- **apt**: đi qua **PackageKit D-Bus** (`org.freedesktop.PackageKit`), gọi thẳng bằng `zbus`.
  PackageKit tự lo khóa dpkg, tiến độ, chữ ký kho và polkit. Không gọi `apt-get` trực tiếp nữa.
- **Waydroid**: cần driver Binder trong kernel. Upstream có driver Binder viết bằng Rust. Nên
  dùng driver có sẵn của kernel distro, không tự viết. Cần xác minh kernel Debian đích bật
  driver nào (`CONFIG_ANDROID_BINDER_IPC*`).

---

## 6. Lấy điểm hay từ các hệ khác

### 6.1 Mỗi lời hứa trong README ứng với một thành phần

| Lời hứa (`README.md`) | Thành phần chịu trách nhiệm | Tiêu chí "đạt" |
|---|---|---|
| Dock kính mờ, nút đèn giao thông, accent đỏ (dòng 89) | B2 `typhon-desktop` (extension, theme `WhiteSur-macOS`, CSS GTK). Thông số theo `scratch/ubuntu-macos/macos-ref/SPEC.md:8-33` | Test ảnh chụp: dock có mặt, nút W4 đúng màu `#FF5F57/#FEBC2E/#28C840` trên một **cài đặt mới** |
| `Super + I` mở Settings, gỡ app 1 chạm kiểu Windows (dòng 89) | C1 `typhon-settings` + P1 `typhon-pkgd` | Phím tắt khai báo trong gschema override. Nút gỡ gọi `io.typhon.Packages1.Remove` |
| Jade-Amethyst Terminal (dòng 89) | B2 (profile terminal trong gói) | Có trong `/usr/share`, không nằm ở `$HOME` của máy dev |
| Dynamic Island giữ 99 thông báo, xóa toast sau 15 s (dòng 89) | I1 + extension GJS | Test VM: gửi 100 `notify-send`, còn đúng 99 |
| Typhon Center cài/gỡ 1 chạm (dòng 90) | P1 + P3 | Cài và gỡ một app Flathub với một app apt trong VM, không cần mở terminal |
| Nhấp đúp `.exe`/`.msi`, quét mã độc, chạy Wine (dòng 90) | P6 | Hoặc làm thật (ClamAV + sandbox), hoặc **sửa README cho đúng**. Không giữ lời hứa sai |
| CLI `typhon …` (dòng 91) | P2 | Đủ 8 lệnh con. `typhon doctor` và `typhon fix` gọi `tyhelpd` |
| ShareByHand bốn hướng, `pair_key` riêng từng thiết bị (dòng 92) | X1 + X2 | Thiết bị chưa ghép đôi bị từ chối (test tự động hai VM) |
| AdBlock Chrome tự cập nhật (dòng 93) | Giữ chính sách trình duyệt (`core/build/configs/95-typhon-adblock.json`) | Policy có mặt sau khi cài mới |
| TyHelp sửa 1 chạm + GRUB Root Recovery (dòng 93) | H1 + B3 + S1 | Mục "Khôi phục" trong GRUB boot được về ảnh chụp gần nhất |
| Đa ngôn ngữ, mặc định tiếng Anh (dòng 94) | G1 (i18n chung). Hiện chuỗi giao diện viết cứng tiếng Việt, ví dụ `"Tất cả"` ở `rust_bridge.py:46` và `typhon-pkg-engine/src/main.rs:459,858` | Không còn chuỗi viết cứng. Có catalog `en`, `vi` |
| Nhân hệ thống bằng Rust (dòng 14, 59) | Toàn bộ mục 5 | Không còn dịch vụ Typhon nào viết bằng Python hay shell, trừ X2 giai đoạn 1 |

### 6.2 Ý tưởng đã được kiểm chứng ở hệ khác

| Lấy từ | Ý tưởng | Áp dụng cho Typhon | Thành phần |
|---|---|---|---|
| macOS Time Machine | Ảnh chụp định kỳ, xem lại và khôi phục theo thời điểm | Cài mặc định lên **btrfs** (subvolume `@`, `@home`). `snapper` chụp theo giờ và trước/sau mỗi giao dịch gói (hook trong `typhon-pkgd`). Mục GRUB "Khôi phục" boot vào ảnh chụp. Trang dòng thời gian trong Settings. Riêng `@home` dùng snapper hoặc `btrbk` ra ổ ngoài | S1 |
| Windows Settings | Ô tìm kiếm tìm được mọi cài đặt, kể cả cài đặt nằm sâu | Chỉ mục tĩnh (sinh lúc build) gồm khóa gsettings, panel GNOME (`gnome-control-center <panel>`) và trang Typhon, có từ khóa đồng nghĩa tiếng Việt/Anh. `Super + I` mở thẳng ô tìm kiếm | C1 |
| ChromeOS, Fedora Silverblue | Cập nhật nguyên khối A/B, tự quay lại bản cũ khi boot lỗi | Giai đoạn 2 trên Debian: phân vùng `/usr` chỉ đọc A/B (dm-verity), cập nhật bằng **systemd-sysupdate**, kernel dạng UKI có ký. `typhon-bootcheck` đánh dấu boot tốt. Boot lỗi 3 lần thì tự về bản cũ (boot counting của systemd-boot). Chọn sysupdate thay vì ostree vì nó gọn hơn, nằm sẵn trong systemd và Debian đã đóng gói. Đổi lại phải chuyển từ GRUB sang systemd-boot, điều này đã tính vào rủi ro R4 | U1 |
| Android | Quyền theo từng app, hỏi lúc chạy | Ứng dụng Flatpak dùng **xdg-desktop-portal** (camera, vị trí, màn hình, tệp). Typhon Center hiển thị quyền tĩnh của app (đọc `flatpak info --show-permissions`) và cho thu hẹp bằng `flatpak override`, giống Flatseal. Ứng dụng apt không có sandbox, và giao diện phải **nói rõ** điều đó | P3 + C1 |
| Huawei Share, Apple AirDrop | Ghép đôi một lần, gửi bằng một cử chỉ, nhận ngay | ShareByHand: ghép đôi bằng mã QR (trao khóa công khai Ed25519), sau đó mutual TLS. mDNS (`_typhon-share._tcp`) thay cho UDP broadcast tự chế. Hỏi trước khi nhận từ thiết bị lạ. Hiệu ứng viền Đỏ→Tím→Đỏ giữ nguyên | X1 |
| Windows "Reset this PC" | Đưa máy về trạng thái gốc mà vẫn giữ dữ liệu | TyHelp "Làm mới hệ thống" = rollback về ảnh chụp sau khi cài + giữ `@home` | H1 + S1 |
| macOS Gatekeeper | Cảnh báo với file tải về từ mạng | `.exe`, AppImage và `.apk` lạ hiện hộp thoại nguồn gốc và quyền. Mặc định chạy trong sandbox | P4 + P5 + P6 |

---

## 7. Mô hình bảo mật

**Những vấn đề có thật trong 1.0.0, phải sửa trước khi làm tính năng mới:**

| # | Vấn đề | Bằng chứng | Cách sửa | Khi nào |
|---|---|---|---|---|
| SEC1 | ShareByHand nhận file và mở URL từ **bất kỳ máy nào trong mạng LAN**, không xác thực, và bật mặc định cho mọi tài khoản mới | `typhon-airdrop-byhand/src/main.rs:780` (`0.0.0.0`), route `/api/upload` và `/api/open-url` (597-640). ISO: `/etc/skel/.config/systemd/user/default.target.wants/airdrop-byhand.service` | Bản vá 1.0.1: thêm token ghép đôi (`require_pairing`, đã có), vẫn bật mặc định theo quyết định của chủ dự án; chỉ nghe trên interface Wi-Fi riêng tư (theo zone của NetworkManager). Bản 2: mutual TLS (X1) | Tháng 1 |
| SEC2 | Telemetry bật sẵn, endpoint bên ngoài, binary không có mã nguồn | ISO `/etc/typhon/telemetry.conf` có `enabled = true`. `tyhelp-telemetry` không có trong repo | Giữ bật mặc định (quyết định của chủ dự án), có công tắc tắt trong TyHelp. Đưa mã nguồn vào repo (H2). Ghi rõ dữ liệu gửi đi trong `README` | Tháng 1 |
| SEC3 | Polkit cho phép chạy cả một **shell root** (`pkexec bash -c …`), nên người dùng không biết mình đang cho phép làm gì | `tyhelp-core/src/main.rs:162-179`, `typhon-pkg-engine/src/main.rs:693,765`, `installer.py:92` | Dịch vụ D-Bus với hành động polkit có tên (`io.typhon.packages.install`…), thông báo nêu tên gói. Không còn shell | Tháng 2-4 |
| SEC4 | Tên gói bắt đầu bằng `-` lọt qua kiểm tra, có thể bị hiểu thành tùy chọn của apt | `sanitize_pkg_name` (`main.rs:569-574`) cho phép `-` ở mọi vị trí | Theo quy tắc tên gói Debian, ký tự đầu phải là chữ thường hoặc số. Thêm `--` trước đối số. PackageKit thay hẳn ở P1 | Tháng 1 |
| SEC5 | Nói ".exe chạy trong hộp cát" nhưng thực tế không cô lập | `typhon-pkg-engine/src/main.rs:813` | Đường mặc định là Bottles (Flatpak). Chạy Wine trực tiếp thì bọc `bwrap` (không có `$HOME`, chỉ có thư mục prefix). Sửa câu chữ | Tháng 6 |
| SEC6 | Kernel ký bằng MOK riêng của máy dev | `CHECKPOINT.md:60-63`, `boot.txt:2` | Ảnh phát hành chỉ dùng kernel đã ký của distro | Tháng 1 |

**Nguyên tắc cho 2.0:**
- **Đặc quyền tối thiểu**: mỗi dịch vụ hệ thống có unit siết chặt (`ProtectSystem=strict`,
  `ProtectHome=`, `NoNewPrivileges=`, `PrivateTmp=`, `CapabilityBoundingSet=` tối thiểu,
  `SystemCallFilter=@system-service`). Dịch vụ phiên chạy với quyền người dùng.
  Có hồ sơ AppArmor cho `typhon-pkgd` và `sharebyhand-d`.
- **Code Rust**: `#![forbid(unsafe_code)]` cho mọi crate, trừ danh sách ngoại lệ có review
  (`mac-titlebars-guard`, PAM module, `typhon-powerd` khi gọi `sched_setaffinity`). Bật
  `cargo-deny` (license, advisory), `cargo audit` trong CI và `clippy -D warnings`.
- **Chuỗi cung ứng cập nhật**: `manifest.json` và ảnh sysupdate được ký bằng khóa phát hành
  (`typhon-release-key.gpg`). `typhon-updated` từ chối file không có chữ ký hoặc sai SHA256.
  Khóa ký để offline, không bao giờ nằm trong CI (`CONTRIBUTING.md:15`).
- **Secure Boot**: shim và kernel của distro. Typhon **không** phát hành module kernel. Nếu
  sau này có module Rust (K1), nó phải được ký và đăng ký MOK có hướng dẫn rõ ràng. Mặc định
  không cài.
- **Ứng dụng**: ưu tiên Flatpak (sandbox + portal). Typhon Center ghi nhãn "Không có sandbox"
  cho apt, AppImage và Wine trực tiếp.
- **Quyền riêng tư**: không có gì gửi ra ngoài nếu người dùng chưa đồng ý rõ ràng. Mọi đường
  mạng đi ra (telemetry, kiểm tra cập nhật, Flathub) được liệt kê trong Settings.

---

## 8. Chiến lược kiểm thử

Máy làm việc hiện là Windows, không có Linux. Kiểm thử chính vì vậy **phải chạy trên CI
Linux**. Máy Windows chỉ dùng để `cargo check --target x86_64-unknown-linux-gnu` cho các crate
không có build script phụ thuộc host. Muốn check được workspace có `zbus` hay `x11rb` thì cần
cài Visual Studio Build Tools, hoặc dùng WSL2.

| Tầng | Công cụ | Chạy ở đâu | Chặn merge? |
|---|---|---|---|
| Unit | `cargo test` (logic thuần: phân tích kết quả apt/flatpak, quy tắc power, giao thức ShareByHand, ghép manifest) | GitHub Actions `ubuntu-latest` | Có |
| Lint | `cargo fmt --check`, `clippy -D warnings`, `cargo deny check` | GitHub Actions | Có |
| Tích hợp D-Bus | `dbus-run-session` + dịch vụ chạy ở bus giả, backend giả (`MockBackend`) cho `typhon-pkgd`, `tyhelpd` | GitHub Actions | Có |
| Gói | build `.deb` bằng `cargo-deb`, `lintian` | GitHub Actions | Có |
| Ảnh hệ thống | `typhon-build` dựng ISO từ danh sách gói | runner Linux (cần quyền root, ~10 GB đĩa trống). Nếu GitHub runner không đủ thì dùng runner tự host | Hằng đêm |
| Boot và giao diện (kiểu openQA) | `typhon-vmtest`: QEMU + OVMF, điều khiển qua QMP (`screendump`, `send-key`), so ảnh với "needle" (vùng cắt + ngưỡng sai khác). Kết quả lệnh đọc qua cổng serial | runner có `/dev/kvm` (cần xác minh runner GitHub hiện có hay không, nếu không thì dùng runner tự host) | Hằng đêm. Trước khi phát hành thì bắt buộc |
| Phần cứng thật | Danh sách kiểm tay: laptop Dell i7-1355U + Goodix (`CHECKPOINT.md:4,6`), boot USB hai lần liên tiếp, vân tay, camera, Wi-Fi | Chủ dự án | Trước khi phát hành |

Bộ test VM tối thiểu, cũng là cổng phát hành:
1. Boot live **có Plymouth** và **không có Plymouth** tới màn hình desktop trong vòng 120 s.
2. `systemctl --failed` và `systemctl --user --failed` không có unit nào. Đây là test bắt đúng
   các lỗi snap, sssd và grub-initrd-fallback của 1.0.0.
3. Cài từ ISO lên đĩa ảo, boot lại **hai lần**. Lần nào cũng thấy dock, favorites và Island.
   Test này bắt đúng lỗi "thiếu app" và lỗi "lần hai thì đơ".
4. `typhon install org.gnome.Calculator` (Flathub) và `typhon install htop` (apt) thành công,
   rồi `typhon remove` sạch.
5. Cập nhật A→B, boot B; làm hỏng B có chủ đích, máy tự về A (từ M12).
6. Hai VM: ShareByHand chưa ghép đôi thì bị từ chối, ghép đôi xong thì truyền được (từ M6).
7. Ảnh chụp: cài một gói, rollback, gói biến mất (từ M5).

---

## 9. Lộ trình theo tháng (bắt đầu 01/2027)

Giả định năng lực: Claude viết phần lớn code và test. Chủ dự án duyệt, chạy trên máy thật,
quyết định thiết kế và phát hành. Năng lực thực tế khoảng **~1,2 người-tuần mỗi tuần lịch**,
vì nút thắt là kiểm thử trên phần cứng và review, không phải tốc độ gõ code. 96 pw / (1,2 × 4,3)
≈ **18,6 tháng**. Lộ trình dưới đây có 18 tháng cộng 2 tháng dự phòng.

| Tháng | Nội dung | Tiêu chí ra (phải đạt hết mới sang tháng sau) |
|---|---|---|
| **M1** (01/2027) | G1 (workspace chung, CI lint + test), B2 (gói `typhon-desktop`), SEC1, SEC2, SEC4, SEC6, gỡ snapd khỏi ảnh, sửa Plymouth trong VM | Bản **1.0.1** được dựng bằng script đã sửa. VM test 1–3 đạt. ShareByHand có khóa ghép đôi. Telemetry bật mặc định, tắt được trong TyHelp (quyết định của chủ dự án) |
| **M2** | B1 `typhon-build` (vẫn trên nền Ubuntu, từ danh sách gói), T1 `typhon-vmtest` chạy hằng đêm | Hai lần build từ cùng một commit cho cùng danh sách gói. Có báo cáo VM test hằng đêm |
| **M3** | P1 `typhon-pkgd` (backend flatpak + PackageKit), P2 CLI `typhon` | VM test 4 đạt. Không còn `pkexec bash -c` trong mã gói |
| **M4** | P3 `typhon-center` (gtk4-rs), H1 + H2 TyHelp bằng Rust, xóa toàn bộ Python trong `app-center/` và `tyhelp/` | Bản **1.1.0**: Center và TyHelp đủ tính năng như bản Python. Đạt checklist phần cứng thật |
| **M5** | S1 `typhon-timevault` (snapper, hook trước/sau giao dịch gói), trình cài mặc định chọn btrfs | VM test 7 đạt. Có mục GRUB khôi phục |
| **M6** | X1 `sharebyhand-d` (ghép đôi + TLS), P4 AppImage, P6 Windows (Bottles + bwrap) | VM test 6 đạt. Bản **1.2.0** |
| **M7** | U1 giai đoạn 1: `typhon-updated` = kiểm tra `manifest.json` có ký → snapshot → apt dist-upgrade → kiểm tra boot | Cập nhật 1.2.0 → 1.2.1 qua OTA trên VM và trên máy thật |
| **M8–M9** | C1 `typhon-settings` (trang Typhon, chỉ mục tìm kiếm, quyền Flatpak) | `Super + I` → gõ "wifi", "bluetooth", "vân tay" đều ra đúng trang. Bản **1.3.0** |
| **M10** | P5 Waydroid, W1 `typhon-powerd` (gộp hai daemon, quy tắc ra file cấu hình) | Cài một `.apk` từ F-Droid và chạy được trong VM có Binder (hoặc trên máy thật nếu VM không hỗ trợ) |
| **M11–M12** | D1 chuyển nền sang Debian: `typhon-build` hướng Debian, kho apt riêng của Typhon, đưa extension lên phiên bản GNOME Shell của Debian đích | ISO Debian đạt VM test 1–4 và 7. Checklist phần cứng thật đạt. Bản **2.0-alpha** |
| **M13–M14** | U1 giai đoạn 2: ảnh `/usr` A/B, systemd-sysupdate, UKI có ký, systemd-boot, `typhon-bootcheck` | VM test 5 đạt (tự rollback) |
| **M15** | X2 (chạy model cử chỉ bằng Rust, tùy chọn), I1 `isled-rs` nếu cần, A1 PAM Rust (chỉ bật khi đã chạy thử song song bản C) | Không mất khả năng đăng nhập trong 50 lần thử vân tay + mật khẩu trên máy thật |
| **M16** | K1 spike Rust-for-Linux (nghiên cứu, không phát hành), dọn nợ, tài liệu cho người đóng góp | Báo cáo spike: build được hay không, có ký được không, có cần thiết hay không |
| **M17–M18** | Ổn định 2.0: sửa lỗi, i18n `en`/`vi`, hiệu năng boot | Bản **2.0.0**: tất cả VM test đạt 7 đêm liên tiếp. Không có lỗi mức P0 đang mở |
| M19–M20 | Dự phòng | — |

Bản phát hành giữa chừng (1.0.1 → 1.3.0) vẫn chạy trên Ubuntu, để người dùng hiện tại có bản
sửa sớm mà không phải chờ Debian.

---

## 10. Rủi ro

| # | Rủi ro | Khả năng | Ảnh hưởng | Giảm thiểu |
|---|---|---|---|---|
| R1 | **Đánh giá thấp công sức.** 96 pw là ước tính của bản nháp đầu. Settings (C1) và chuyển Debian (D1) thường kéo dài gấp 1,5–2 lần | Cao | Trễ 2.0 | Cắt theo ưu tiên: P2/P3 có thể dời sau 2.0. Bản 1.x vẫn có giá trị riêng |
| R2 | **Extension GNOME Shell vỡ khi đổi phiên bản GNOME.** Phần macOS được viết cho GNOME Shell 51 (`CHECKPOINT.md:4`). Debian đích có thể dùng GNOME khác (cần xác minh) | Cao | Mất giao diện đã hứa | Test ảnh chụp cho từng hạng mục SPEC. Ghi `shell-version` chính xác. Dành thời gian port trong M11–M12 |
| R3 | **Phụ thuộc bên thứ ba**: Isle (`io.github.zickrian.isle`), WhiteSur (GPLv3, `CHECKPOINT.md:51`), MediaPipe | Trung bình | License, bỏ bảo trì | Liệt kê trong `THIRD-PARTY.md`. Kiểm tra license trước khi phân phối. Có kế hoạch thay (I1, X2) |
| R4 | **Đổi bootloader và bố cục phân vùng (A/B)** làm hỏng máy đã cài 1.x | Trung bình | Mất dữ liệu | A/B chỉ áp dụng cho bản cài mới 2.0. Máy 1.x đi theo đường apt + snapshot. Có hướng dẫn chuyển tay |
| R5 | **Waydroid và Binder** không chạy trong VM CI, hoặc kernel Debian không bật driver | Trung bình | Không test tự động được Android | Test trên máy thật. Ghi rõ "thử nghiệm" trong Center |
| R6 | **Binding Rust chưa chín** (libflatpak, PackageKit không có crate chính thức) | Trung bình | Chậm P1 | Gọi D-Bus của PackageKit trực tiếp bằng zbus. Flatpak có thể dùng CLI làm đường dự phòng |
| R7 | **Chỉ có một máy thật** (laptop Dell, `CHECKPOINT.md:4`) | Cao | Lỗi driver trên máy người khác | Kênh beta và khảo sát (`survey/`). TyHelp thu thập chẩn đoán **khi người dùng đồng ý** |
| R8 | **Máy dev là Windows, không có Linux** | Cao | Vòng lặp sửa và test chậm | Mọi test chạy trên CI. Cân nhắc WSL2 hoặc một máy Linux tự host làm runner |
| R9 | **PAM module lỗi khóa người dùng ra ngoài** | Thấp | Rất nặng | Bản C giữ làm mặc định cho tới khi bản Rust qua 50 lần thử. Luôn có `pam_unix` dự phòng |
| R10 | **Lời hứa trong README đi trước code** (quét mã độc, `pair_key`, CLI) | Đã xảy ra | Mất lòng tin, rủi ro bảo mật | Sửa README trong M1 để chỉ ghi những gì đã có. Mỗi lời hứa gắn với một test ở mục 6.1 |
| R11 | **Ảnh 4,88 GiB** (`README.md:11`) quá to cho GitHub và người dùng | Trung bình | Khó tải | Ảnh dựng từ danh sách gói sẽ gọn hơn ảnh chụp máy dev (bỏ Android tools, `aircrack-ng`… có trong `core/build-info/packages.txt`). Đặt mục tiêu < 3 GiB |

---

## 11. Việc làm ngay (tuần đầu M1)

1. Tạo `core/rust/` (workspace chung), chuyển 6 crate hiện có vào, thêm CI lint + test.
2. Vá SEC1/SEC2/SEC4 trên code hiện tại, ra bản 1.0.1.
3. Viết `debian/` cho gói `typhon-desktop`: extension, theme và các unit người dùng chuyển từ
   `%h/.local/bin` sang `/usr/libexec/typhon`.
4. Sửa README phần ".exe quét mã độc", "`pair_key`" và "CLI `typhon`" cho khớp với code.
5. Xóa `core/build/app-center/catalog.py` và `installer.py` vì không còn được dùng.

## Phụ lục: các file đã đọc

`README.md`, `CONTRIBUTING.md`, `BRANDING.md`, `manifest.json`, `core/README.md`,
`core/daemons/**` (Cargo.toml, 2 `main.rs`), `core/build/rust-core/**` (Cargo.toml, 4 `main.rs`),
`core/build/app-center/*.py` (5 file), `core/build/tyhelp/{tyhelp.py,telemetry-toggle}`,
`core/build/settings/typhon_island_settings.py` (lướt), `core/build/scripts/{build-typhon-iso.sh,test-typhon-qemu.sh}`,
`core/build/configs/{os-release,99-typhon-defaults.gschema.override}`, `core/config/systemd/user/*.service`,
`core/build-info/{boot.txt,kernels.txt,snaps.txt}`, `scratch/ubuntu-macos/{DIFF.md,CHECKPOINT.md,macos-ref/SPEC.md}`,
`scratch/typhon-daemons/src/{airdropd.rs,power_guard.rs}` (lướt), `scratch/ubuntu-macos/dot3b/pam_touchid_sudo.c` (đầu file).
`SPEC.md` không nằm ở `scratch/ubuntu-macos/SPEC.md` như yêu cầu ghi, mà ở `scratch/ubuntu-macos/macos-ref/SPEC.md`.
`DIFF.md` chỉ có 3 dòng và báo "0 mục lệch".
Trong ISO, các file đã kiểm: `/etc/skel/**`, `/usr/share/gnome-shell/extensions`,
`/usr/share/icons/WhiteSur-macOS`, `/usr/share/applications/{typhon-center,tyhelp,typhon-facebook,google-chrome}.desktop`,
`/etc/typhon/telemetry.conf`, `/etc/systemd/system/tyhelp-telemetry.{timer,service}`,
`/etc/systemd/system/timers.target.wants/`.
