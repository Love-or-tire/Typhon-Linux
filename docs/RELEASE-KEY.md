# Khóa ký phát hành Typhon

`typhon-updated` chỉ tin `manifest.json` khi có chữ ký `manifest.json.asc` đúng khóa. Khóa **riêng** chỉ
chủ dự án giữ: không đưa vào git, không gửi qua chat, không chép vào máy hay dịch vụ khác.

## Khóa đang được tin

| Vân tay | Khóa công khai | Ghi chú |
|---|---|---|
| `6307 B364 EC59 1021 3A6A  E6D8 EB0F 482B DCD5 4565` | `core/config/release-keys/typhon-release-6307B364.gpg` | Khóa mới, tạo 13/12/2026, dùng để ký từ nay |
| `0C52 D7B6 4867 FBE0 5F9D  58D7 247F 3EDD DA24 5F45` | `typhon-release-key.gpg` | Khóa 1.0.0, còn tin cho đến khi chủ dự án bỏ |

Danh sách vân tay được ghim ở `core/config/release-keys/fingerprints`. Bỏ một khóa: xóa vân tay và file của
nó. Lưu ý khóa công khai chứa địa chỉ email của người tạo, ai xem được repo sẽ thấy.

Các bước 1–4 dưới đây chỉ cần khi **thay khóa**. Với khóa hiện tại chỉ còn bước 3 (cất bản sao khóa riêng)
và bước 5 (ký).

## 1. Tạo khóa

```bash
gpg --quick-generate-key "Typhon Release Signing <release@typhon.local>" ed25519 sign 3y
```

GPG hỏi mật khẩu bảo vệ khóa trong một hộp thoại. Chọn mật khẩu dài, khác mật khẩu máy.

## 2. Xem vân tay

```bash
gpg --list-keys --with-fingerprint release@typhon.local
```

## 3. Cất bản sao khóa riêng ra ngoài máy

Cắm một USB riêng (không phải USB cài Typhon), thay `TEN_USB` bằng tên ổ:

```bash
gpg --armor --export-secret-keys 6307B364EC5910213A6AE6D8EB0F482BDCD54565 > /media/$USER/TEN_USB/typhon-release-secret.asc
```

```bash
cp ~/.gnupg/openpgp-revocs.d/*.rev /media/$USER/TEN_USB/
```

File `.rev` dùng để hủy khóa nếu bị lộ. Rút USB và cất.

## 4. Đặt khóa công khai

Chạy trong thư mục repo, thay `VAN_TAY` bằng vân tay khóa mới:

```bash
gpg --armor --export VAN_TAY > core/config/release-keys/typhon-release.gpg
```

Thêm `VAN_TAY` (viết liền) vào `core/config/release-keys/fingerprints`, rồi commit hai file đó (chỉ có phần
công khai). Một máy đã cài có thể chỉ tin riêng một khóa của nó:

```bash
sudo install -D -m 644 core/config/release-keys/typhon-release.gpg /etc/typhon/release-key.gpg
```

## 5. Ký mỗi lần phát hành

Sửa `manifest.json` (phiên bản, `"published": true`, `sha256` và `size_bytes` của ISO), rồi:

```bash
gpg --armor --local-user 6307B364EC5910213A6AE6D8EB0F482BDCD54565 --output manifest.json.asc --detach-sign manifest.json
```

Commit cả `manifest.json` và `manifest.json.asc`. Sửa manifest một ký tự là phải ký lại.

## 6. Kiểm tra

```bash
typhon-updated verify manifest.json --key core/config/release-keys/typhon-release-6307B364.gpg
```

Trên máy đã cài, lệnh nằm ở `/usr/libexec/typhon/typhon-updated`. `typhon-updated check` tải manifest từ
GitHub; repo đang để riêng tư nên chỉ chạy được khi repo công khai, hoặc khi chỉ đường dẫn khác bằng
`--url https://…/manifest.json` (file `.asc` đặt cạnh nó).
