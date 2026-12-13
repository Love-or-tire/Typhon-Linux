# Khóa ký phát hành Typhon

`typhon-updated` chỉ tin `manifest.json` khi có chữ ký `manifest.json.asc` đúng khóa. Khóa **riêng** chỉ
chủ dự án giữ: không đưa vào git, không gửi qua chat, không chép vào máy hay dịch vụ khác.

Repo đang có sẵn một khóa công khai (`typhon-release-key.gpg`, vân tay
`0C52 D7B6 4867 FBE0 5F9D 58D7 247F 3EDD DA24 5F45`, tạo 06/12/2026). Nếu bạn không giữ khóa riêng của
nó thì tạo khóa mới theo các bước dưới và thay file đó.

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
gpg --armor --export-secret-keys release@typhon.local > /media/$USER/TEN_USB/typhon-release-secret.asc
```

```bash
cp ~/.gnupg/openpgp-revocs.d/*.rev /media/$USER/TEN_USB/
```

File `.rev` dùng để hủy khóa nếu bị lộ. Rút USB và cất.

## 4. Đặt khóa công khai

Chạy trong thư mục repo:

```bash
gpg --armor --export release@typhon.local > typhon-release-key.gpg
```

Máy đã cài có thể dùng khóa khác với khóa đi kèm gói:

```bash
sudo install -D -m 644 typhon-release-key.gpg /etc/typhon/release-key.gpg
```

Sau đó commit `typhon-release-key.gpg` (chỉ có phần công khai).

## 5. Ký mỗi lần phát hành

Sửa `manifest.json` (phiên bản, `"published": true`, `sha256` và `size_bytes` của ISO), rồi:

```bash
gpg --armor --local-user release@typhon.local --output manifest.json.asc --detach-sign manifest.json
```

Commit cả `manifest.json` và `manifest.json.asc`. Sửa manifest một ký tự là phải ký lại.

## 6. Kiểm tra

```bash
typhon-updated verify manifest.json --key typhon-release-key.gpg
```

Trên máy đã cài, lệnh nằm ở `/usr/libexec/typhon/typhon-updated`. `typhon-updated check` tải manifest từ
GitHub; repo đang để riêng tư nên chỉ chạy được khi repo công khai, hoặc khi chỉ đường dẫn khác bằng
`--url https://…/manifest.json` (file `.asc` đặt cạnh nó).
