# Dựng ISO Typhon 1.0.1

Có hai cách dựng ISO:

| Cách | Script | Nguồn hệ thống | Chạy ở đâu |
|---|---|---|---|
| CI (khuyên dùng) | `core/build/scripts/typhon-build.sh` | `debootstrap` Debian `forky` ở mốc snapshot trong `core/build/build.lock` + danh sách gói `core/build/packages/typhon-1.0.1.list` | GitHub Actions (workflow **Build ISO**) hoặc bất kỳ máy nào chạy Debian hoặc hệ dựa trên Debian, có `sudo` |
| Máy dựng | `core/build/scripts/build-typhon-iso.sh` | chép **chính hệ thống đang chạy** (rsync `/`) | chỉ trên máy Typhon nền Debian đã cài; máy dùng kho Ubuntu bị từ chối |

Hai script dùng chung `core/build/scripts/lib-typhon-rootfs.sh` (nhận diện Typhon, gói
`typhon-desktop`, icon WhiteSur, dọn hệ thống cho phiên live, squashfs, menu GRUB).

## Nền Debian

Nền là Debian `forky`: GNOME 51 (extension `typhon-user-theme` chỉ hỗ trợ 51; `trixie` có GNOME 48).
Danh sách gói không có `snapd`, `ubuntu-*`, Ubuntu Pro hay gói ngôn ngữ của Ubuntu. Phiên live dùng
`live-boot` và `live-config` (user `typhon`, mật khẩu `live`); trình cài gỡ chúng khỏi máy đã cài.

Còn hai thứ có gốc Ubuntu, lấy từ kho Debian: theme GTK3 `Yaru-red-dark` (`gtk-theme` trong override)
và schema dash-to-dock dùng chung với dock. Các mục `:ubuntu` trong override chỉ có tác dụng trên máy
còn chạy phiên Ubuntu; bỏ chúng khi máy đó đã chuyển nền.

## Phiên bản được ghim

| Đầu vào | Ghim ở | Cách đổi |
|---|---|---|
| Kho Debian (snapshot.debian.org) | `core/build/build.lock` | `typhon-build lock update` |
| Rust | `core/rust/rust-toolchain.toml` | sửa `channel` |
| Image CI | `container:` trong workflow, theo digest | sửa tay |
| Logo, hình nền, Plymouth | `core/build/assets.sha256` | `typhon-build assets lock` |
| Google Chrome | không ghim, được phép khác phiên bản khi so manifest | `floating` trong `build.lock` |

ISO dựng xong dùng kho Debian bình thường, không dùng snapshot, nên vẫn nhận bản cập nhật.

Lệnh chạy trong `core/rust`, dạng `cargo run -p typhon-build -- <lệnh>`:

- `lock check`: kiểm mọi đầu vào đã ghim.
- `lock update [--snapshot 20261212T000000Z] [--only <manifest>] [--dry-run]`: đổi mốc, in các gói đổi.
- `assets verify | fetch | lock | export <thư mục>`: kiểm, tải, ghim lại, xuất file để đưa lên release.
- `manifest diff <cũ> <mới>`: mã thoát 0 là giống, 1 là khác, 2 là không so được.

Kiểm tái lập: chạy `typhon-build.sh` hai lần (lần sau thêm `TYPHON_MANIFEST_ONLY=1` để bỏ bước
tạo ISO) rồi `manifest diff`. Job `reproducible` trên CI làm đúng việc này.

## Boot thử ISO trên máy mình

Cần `qemu-system-x86`, `ovmf`, `xorriso` và khoảng 5 GB RAM trống. Trong `core/rust`:

```bash
cargo run --release -p typhon-vmtest -- boot ~/typhon-out/typhon-1.0.1-amd64.iso --out /var/tmp/vmtest
```

Mã thoát 0 là đạt, 1 là trượt, 2 là không chạy được. Thêm `--variant plymouth` để chỉ boot một lần,
`--needles tools/typhon-vmtest/needles` để kiểm cả dock và Island trên ảnh màn hình.
ISO dựng trước ngày 13/12/2026 luôn trượt vì báo cáo boot chưa có phần desktop và unit người dùng.

## Lấy ISO từ CI

Workflow `.github/workflows/build-iso.yml` (**Build ISO**) chạy khi bấm *Run workflow* hoặc khi
đẩy tag `v*`. Các job:

1. `deb`: dựng gói `typhon-desktop` trong `debian:forky` (ghim theo digest).
2. `iso`: chạy `typhon-build.sh` trong container `debian:forky`: debootstrap, cài gói theo danh sách,
   cài `typhon-desktop`, nén squashfs zstd, tạo ISO BIOS + UEFI bằng `grub-mkrescue`. Không đọc
   được snapshot, hoặc thiếu một gói trong danh sách, thì build dừng.
3. `reproducible`: dựng lại danh sách gói lần nữa và so hai manifest.
4. `vmtest`: `typhon-vmtest` boot ISO hai lần trong QEMU (q35, OVMF, 4 GB RAM, KVM): mục mặc định
   của GRUB và mục tắt Plymouth. Mỗi lần đạt khi tới desktop trong 120 giây, có phiên đồ họa của
   user `typhon`, và không unit hệ thống hay unit người dùng nào lỗi. Các dòng `TYPHON-LIVE:` do
   dịch vụ `typhon-live-report-*` trong ảnh live in ra `ttyS0` (chỉ khi boot live).

Tải về ở trang của lần chạy, mục **Artifacts**:

| Artifact | Nội dung |
|---|---|
| `typhon-iso` | `typhon-1.0.1-amd64.iso.part00`, `.part01`…, `SHA256SUMS`, `typhon-1.0.1-amd64.manifest` (danh sách gói) |
| `vmtest` | `report.md`, `report.json`; mỗi lần boot có `serial.log`, `screen.png` và ảnh chụp mỗi phút |
| `typhon-desktop-deb` | gói `typhon-desktop_*.deb` |

ISO được chia thành từng phần dưới 2 GiB (giới hạn file đính kèm của GitHub Release). Ghép lại
và kiểm tra:

```bash
unzip typhon-iso.zip -d typhon-iso && cd typhon-iso
cat typhon-1.0.1-amd64.iso.part* > typhon-1.0.1-amd64.iso
sha256sum -c --ignore-missing SHA256SUMS
```

Trên Windows (PowerShell):

```powershell
cmd /c copy /b typhon-1.0.1-amd64.iso.part00+typhon-1.0.1-amd64.iso.part01 typhon-1.0.1-amd64.iso
Get-FileHash typhon-1.0.1-amd64.iso -Algorithm SHA256
```

(thêm `+...part02` nếu có), rồi so mã băm với dòng `typhon-1.0.1-amd64.iso` trong `SHA256SUMS`.
Artifact giữ 14 ngày.

Khác với ISO dựng trên máy:

- Không ký GPG (khoá phát hành không nằm trên CI) và không có bản Secure Boot ký MOK.
- Logo, hình nền và theme Plymouth `typhon-boot` không nằm trong git (`core/build/.gitignore`):
  ISO CI dùng hình nền và theme khởi động mặc định của Debian, log ghi `CẢNH BÁO`.
- Google Chrome lấy từ kho apt của Google (`TYPHON_CHROME=0` để bỏ). LibreOffice, VLC, snap
  (Firefox, Thunderbird) và công cụ lập trình/pentest của bản 1.0.0 không có trong danh sách gói.
- Chưa có trình cài đặt lên ổ cứng: ISO là bản live.

Dựng như CI trên máy của mình (cần khoảng 20 GB trống):

```bash
sudo env TYPHON_DESKTOP_DEB="$PWD/typhon-desktop_1.0.1_amd64.deb"      TYPHON_WORK_DIR=/var/tmp/typhon-build      bash core/build/scripts/typhon-build.sh
```

Biến khác: `TYPHON_SUITE` (mặc định `forky`), `TYPHON_MIRROR`, `TYPHON_PKG_LIST`,
`TYPHON_OUT_DIR` (mặc định `core/build/release`), `TYPHON_CHROME`.

## Dựng trên máy Typhon đã cài

Mọi lệnh dưới đây chạy từ gốc repo (thư mục `src/`), trên máy Typhon đã cài.

### Cần có

- Máy Typhon nền Debian đã cài, có mạng. Script tải WhiteSur-icon-theme từ GitHub.
- Trống ít nhất gấp đôi dung lượng hệ thống trong `/var/tmp` (chroot nằm ở
  `/var/tmp/typhon-iso-work`) và thêm khoảng 5 GB trong `core/build/release`.
- Những gì có trên máy sẽ vào ISO, trừ `/home`, `/root`, Wi-Fi đã lưu, log và các mục loại trừ
  trong bước [2/7] của script. Gỡ app không muốn phát hành trước khi dựng.

### 1. Dựng gói `typhon-desktop`

Chạy bằng tài khoản thường, không dùng `sudo`:

```bash
sudo apt-get install -y --no-install-recommends \
  build-essential dpkg-dev debhelper rustup pkg-config \
  libglib2.0-bin libglib2.0-dev libgtk-4-dev gsettings-desktop-schemas-dev \
  libx11-dev libxfixes-dev libxi-dev libxcb1-dev
rustup toolchain install stable --profile minimal
rustup default stable

cd core/packaging/typhon-desktop
dpkg-buildpackage -us -uc -b -d
cd ../../..
ls core/packaging/typhon-desktop_1.0.1_*.deb
```

`-d` bỏ qua kiểm tra Build-Depends `cargo`/`rustc` của apt, vì Rust lấy từ rustup (zbus cần Rust
1.87 trở lên). Không có `libgtk-4-dev` thì thêm `DEB_BUILD_PROFILES=pkg.typhon-desktop.noframes`
để bỏ helper khung cửa sổ X11.

Cũng có thể lấy gói dựng sẵn: chạy workflow **Build ISO** trên GitHub, tải artifact
`typhon-desktop-deb` và giải nén.

### 2. Dựng ISO

```bash
cd core/build
sudo TYPHON_DESKTOP_DEB="$PWD/../packaging/typhon-desktop_1.0.1_amd64.deb" \
     TYPHON_SECUREBOOT=0 \
     ./scripts/build-typhon-iso.sh
```

Biến môi trường phải đặt **sau** `sudo`. Viết `TYPHON_DESKTOP_DEB=... sudo ./scripts/...` thì
`sudo` xoá biến (env_reset), script không thấy gói và lặng lẽ dùng cách chép file cũ.

- `TYPHON_DESKTOP_DEB`: đường dẫn tuyệt đối tới gói ở bước 1. Script cài gói vào chroot.
  ShareByHand được bật sẵn cho mọi người dùng và chỉ nhận file từ máy đã ghép đôi.
- `TYPHON_SECUREBOOT=0`: ISO dùng `grub-mkrescue`, không ký. Đặt `1` để dựng bản có shim và
  kernel ký bằng khoá MOK trong `core/build/keys` (không bao giờ commit thư mục này).
- `TYPHON_VERSION` (mặc định `1.0.1`): tên file ISO, `os-release`, `lsb-release`, menu GRUB.
- `TYPHON_GPG_PASSPHRASE_FILE` (không bắt buộc): file chứa passphrase của khoá ký phát hành,
  `chmod 600`. Không có thì gpg hỏi passphrase.
- `WHITESUR_ICONS_COMMIT`, `WHITESUR_ICONS_SHA256`: chỉ đổi khi nâng phiên bản icon. Phải đổi cả
  hai cùng lúc.

Kết quả trong `core/build/release/`:

| File | Nội dung |
|---|---|
| `typhon-1.0.1-amd64.iso` | ISO live UEFI + BIOS |
| `typhon-1.0.1-amd64.iso.asc` | Chữ ký GPG tách rời |
| `SHA256SUMS` | Mã băm của ISO |
| `typhon-release-key.gpg` | Khoá công khai để người dùng kiểm chữ ký |

Kiểm tra nhanh:

```bash
cd release
sha256sum -c SHA256SUMS
gpg --verify typhon-1.0.1-amd64.iso.asc typhon-1.0.1-amd64.iso
cd ..
```

### 3. Thử trong máy ảo

```bash
./scripts/test-typhon-qemu.sh
```

Script mở `release/typhon-1.0.1-amd64.iso` bằng QEMU (KVM nếu có, UEFI nếu có OVMF).

### 4. Ghi ra USB

```bash
lsblk -o NAME,SIZE,TRAN,LABEL,MOUNTPOINT
sudo ./scripts/flash-typhon-usb.sh /dev/sdX
```

Thay `/dev/sdX` bằng **cả ổ** USB (không phải phân vùng như `/dev/sdX1`). Script kiểm chữ ký GPG
bằng keyring của tài khoản gọi `sudo`, chặn ổ `nvme`/`loop` và USB có nhãn `P`, rồi ghi bằng
`dd`. Mọi dữ liệu trên USB sẽ mất. Muốn ghi một ISO khác thì truyền đường dẫn làm tham số thứ hai.

## Việc sau này

- Đưa logo, hình nền, theme Plymouth và icon Typhon Center vào git (hoặc một gói riêng) để ISO CI
  giống hẳn bản dựng trên máy.
- Ký ISO trên CI: khoá GPG nằm trong secret của repo. Bản Secure Boot ký MOK vẫn ký tay.
- Thêm trình cài đặt lên ổ cứng vào ISO.
- `vmtest` chạy hằng đêm khi workflow có trên `main` (GitHub chỉ chạy lịch trên nhánh mặc định).
