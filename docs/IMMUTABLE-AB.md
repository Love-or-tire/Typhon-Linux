# Giai đoạn 3: gốc bất biến, cập nhật nguyên tử A/B (thiết kế)

Trạng thái: thiết kế, chưa áp lên máy. Máy Ubuntu hiện tại là ext4 một phân vùng; không đổi
bố cục đĩa khi chưa có ảnh thử trong VM và chưa được chủ máy duyệt (đụng đĩa = hỏi trước).

## Bố cục đĩa (UEFI, GPT)
| Phân vùng | Dùng | FS | Ghi chú |
|---|---|---|---|
| ESP 512 MB | `systemd-boot`, UKI | vfat | `/efi` |
| `rootfs_A` / `rootfs_B` | `/usr` + hệ thống, **ro** | erofs hoặc ext4 + dm-verity | 1 cái đang chạy, 1 cái nhận bản mới |
| `var` | `/var` | ext4/btrfs | ghi được |
| `home` | `/home` | ext4/btrfs | tách hẳn, không bao giờ bị cập nhật chạm tới |

`/bin /sbin /lib` là symlink vào `/usr` (merged-usr). `/etc` = overlayfs: lower = `/usr/etc` (mặc định
từ ảnh), upper = `/var/lib/typhon/etc`, nên cập nhật không xoá cấu hình người dùng.
`/usr` mount `ro`; công cụ cần ghi tạm dùng `typhon dev-mode` (overlay `/usr` trong tmpfs, mất khi reboot).

## Cập nhật A/B
Chọn **`systemd-sysupdate` + `systemd-boot` boot counting** (có sẵn trong Debian/Ubuntu, ít phụ
thuộc hơn RAUC; RAUC chỉ xét lại nếu cần ký bundle phức tạp hơn).
1. `typhon-updated` (đã có, kiểm chữ ký GPG và SHA256 manifest) tải ảnh rootfs về phân vùng không hoạt động.
2. `systemd-sysupdate` ghi vào slot rảnh, kiểm hash dm-verity.
3. Tạo entry `typhon-<ver>+3.efi` (boot counting 3 lần). Boot lỗi 3 lần → `systemd-boot` quay về entry cũ.
4. `systemd-bless-boot` đánh dấu tốt sau khi `typhon-health.target` (mạng, GDM, island chạy) đạt.
5. Rollback tay: `typhon rollback`.
Khoá: ảnh và manifest ký bằng khoá phát hành (xem `docs/RELEASE-KEY.md`); client tin theo vân tay đã ghim.

## Thứ tự thực hiện an toàn
1. Dựng ảnh thử trong QEMU/OVMF (CI), kiểm boot, boot hỏng → rollback tự động.
2. Cài vào USB/VM, chưa phải máy chính.
3. Chủ máy duyệt rồi mới chia lại đĩa máy thật (có backup + ảnh đĩa).

## App trên gốc bất biến
Flatpak (Flathub) cho app ngoài, `typhon-pkgd` cho gói Typhon qua OTA, gói Zalo của Typhon ở R2.
App cần ghi `/usr` không được hỗ trợ.

## Còn thiếu / cần máy
Chưa kiểm: kernel 7.3.1 có `erofs`, `overlayfs`, `dm-verity`; ESP hiện tại; MOK/shim (đang TODO ở bộ nhớ dự án).
