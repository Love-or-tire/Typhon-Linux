# Dựng ISO Typhon 1.0.1

`core/build/scripts/build-typhon-iso.sh` chép **chính hệ thống đang chạy** (rsync `/`) vào một
chroot rồi đóng thành ISO live. Vì vậy ISO chỉ dựng được trên một máy Typhon đã cài, không dựng
được trên GitHub Actions. Workflow `.github/workflows/build-iso.yml` (chạy tay) chỉ chuẩn bị và
kiểm tra: dựng gói `typhon-desktop` (tải về ở mục Artifacts), kiểm cú pháp script, kiểm mã SHA-256
của WhiteSur-icon-theme và tên `icon-theme`.

Mọi lệnh dưới đây chạy từ gốc repo (thư mục `src/`), trên máy Typhon đã cài.

## Cần có

- Máy Typhon (Ubuntu 26.10 + GNOME) đã cài, có mạng. Script tải WhiteSur-icon-theme từ GitHub.
- Trống ít nhất gấp đôi dung lượng hệ thống trong `/var/tmp` (chroot nằm ở
  `/var/tmp/typhon-iso-work`) và thêm khoảng 5 GB trong `core/build/release`.
- Những gì có trên máy sẽ vào ISO, trừ `/home`, `/root`, Wi-Fi đã lưu, log và các mục loại trừ
  trong bước [2/7] của script. Gỡ app không muốn phát hành trước khi dựng.

## 1. Dựng gói `typhon-desktop`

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

Cũng có thể lấy gói dựng sẵn: chạy workflow **ISO prerequisites** trên GitHub, tải artifact
`typhon-desktop-deb` và giải nén.

## 2. Dựng ISO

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

## 3. Thử trong máy ảo

```bash
./scripts/test-typhon-qemu.sh
```

Script mở `release/typhon-1.0.1-amd64.iso` bằng QEMU (KVM nếu có, UEFI nếu có OVMF).

## 4. Ghi ra USB

```bash
lsblk -o NAME,SIZE,TRAN,LABEL,MOUNTPOINT
sudo ./scripts/flash-typhon-usb.sh /dev/sdX
```

Thay `/dev/sdX` bằng **cả ổ** USB (không phải phân vùng như `/dev/sdX1`). Script kiểm chữ ký GPG
bằng keyring của tài khoản gọi `sudo`, chặn ổ `nvme`/`loop` và USB có nhãn `P`, rồi ghi bằng
`dd`. Mọi dữ liệu trên USB sẽ mất. Muốn ghi một ISO khác thì truyền đường dẫn làm tham số thứ hai.

## Việc sau này: dựng ISO trên CI

Chưa làm. Ghi lại để cân nhắc:

- Thay bước rsync bằng `debootstrap` (hoặc `mmdebstrap`) một hệ Ubuntu 26.10 sạch, cài
  `ubuntu-desktop-minimal`, kernel, `casper`, rồi cài `typhon-desktop.deb`. Phần còn lại của
  script (bước [3/7] đến [7/7]) phần lớn dùng lại được.
- Những gì đang lấy từ máy người dựng phải có nguồn khác: Typhon Center, TyHelp, Plymouth,
  hình nền, file `.desktop` và app trong dock (kiểm tra `favorite-apps` ở bước [3/7] sẽ báo lỗi
  nếu thiếu).
- Runner của GitHub cần `sudo` cho chroot và mount. ISO khoảng 4–5 GB, lớn hơn giới hạn 2 GiB
  cho mỗi file đính kèm GitHub Release, nên phải chia nhỏ file hoặc đưa lên nơi lưu trữ khác.
- Khoá ký GPG và MOK phải nằm trong secret của repo. Với bản ký Secure Boot thì nên giữ ký tay
  trên máy chủ dự án.
