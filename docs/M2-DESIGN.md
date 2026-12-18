# M2: build ISO tái lập được và VM test hằng đêm

> 2026-12-13: nền đã chuyển từ Ubuntu `stonking` sang Debian `forky`. Chỗ nào dưới đây ghi
> snapshot.ubuntu.com thì nay là snapshot.debian.org; xem `docs/BUILD-ISO.md`.

Trạng thái: bản nháp, 13/12/2026. Bổ sung cho [RUST-PLAN.md](RUST-PLAN.md) (mục 5 dòng B1, T1; mục 8; mục 9 dòng M2).
Viết theo cây làm việc tại commit `19d61f0`, cộng các thay đổi chưa commit ở `typhon-build.sh` và danh sách gói lúc đọc.

## 1. Tiêu chí ra của M2

1. Hai lần build từ cùng một commit cho cùng danh sách gói (`filesystem.manifest` giống hệt).
2. Có báo cáo VM test hằng đêm.

Công theo kế hoạch: B1 `typhon-build` 6 người-tuần, T1 `typhon-vmtest` 4 người-tuần.

## 2. Đã có sẵn

- `core/build/scripts/typhon-build.sh`: debootstrap, cài theo danh sách gói, cài `typhon-desktop`, tạo ISO, `SHA256SUMS`, manifest.
- `.github/workflows/build-iso.yml`: dựng `.deb`, dựng ISO, job `vmtest` boot QEMU với KVM, đọc báo cáo serial (`typhon-live-report`), chụp màn hình.
- Icon WhiteSur đã ghim theo commit và SHA-256.

Vì vậy M2 không phải viết từ đầu. Việc chính là ghim đầu vào và nâng job `vmtest`.

## 3. Chỗ chưa tái lập được

| # | Đầu vào trôi | Ở đâu | Đề xuất |
|---|---|---|---|
| D1 | Kho Ubuntu đổi hằng ngày | `MIRROR=archive.ubuntu.com`, gồm cả `-backports` và `security.ubuntu.com` | Ghim một mốc [snapshot.ubuntu.com](https://snapshot.ubuntu.com) vào một file lock trong git, dùng cho cả debootstrap và apt |
| D2 | Thiếu `stonking` thì tự lấy bản mới nhất | bước 2/9 | Bỏ. Lỗi thì dừng |
| D3 | Gói không có trong kho bị bỏ qua, chỉ cảnh báo | bước 4/9 (`SKIPPED`) | Mặc định dừng build |
| D4 | Google Chrome lấy bản `stable` mới nhất, ngoài snapshot | bước 4/9 | Cần quyết định, xem mục 7 |
| D5 | Rust `stable` và image `ubuntu:rolling` | job `deb` | Thêm `core/rust/rust-toolchain.toml`, ghim image theo digest |
| D6 | `assets/`, `plymouth/` không nằm trong git | `core/build/.gitignore` | Cần quyết định, xem mục 7. Hiện ISO build ở máy và ở CI khác nhau |

Tiêu chí M2 chỉ đòi cùng danh sách gói, chưa đòi ISO giống nhau từng byte. Giống từng byte (`SOURCE_DATE_EPOCH`, thứ tự file trong squashfs) để sau.

## 4. B1: việc cần làm

| Mã | Việc | Phụ thuộc |
|---|---|---|
| B1.1 | File lock (suite, mốc snapshot) và cho `typhon-build.sh` đọc nó. **Cần xác minh trước:** debootstrap chạy được với URL snapshot của `stonking` | luồng chính commit xong `typhon-build.sh` |
| B1.2 | Chế độ chặt: bỏ fallback suite, thiếu gói thì dừng (D2, D3) | B1.1, rà lại danh sách gói |
| B1.3 | Ghim Rust và image (D5) | không |
| B1.4 | Chrome và assets (D4, D6) | quyết định của chủ dự án |
| B1.5 | Kiểm tra tái lập: build hai lần, so hai manifest, khác thì đỏ | B1.1 đến B1.4 |
| B1.6 | Lệnh cập nhật lock (chọn mốc mới, in gói đổi) | B1.5 |
| B1.7 | Bỏ `build-typhon-iso.sh` (chép máy đang chạy) | B1.5, ISO CI đủ tính năng |

**Về crate `typhon-build`:** đề xuất M2 giữ script bash đang chạy được, chỉ viết bằng Rust phần lock, so manifest (B1.5, B1.6). Chuyển cả quy trình sang Rust không giúp đạt tiêu chí nào của M2. Đây là chỗ khác RUST-PLAN mục 5, cần chủ dự án đồng ý.

## 5. T1: `typhon-vmtest`

Crate mới trong workspace `core/rust`, thay đoạn shell trong job `vmtest`. Chạy được cả ở máy (có `/dev/kvm`) và CI.

| Mã | Việc | Phụ thuộc |
|---|---|---|
| T1.1 | Khởi động QEMU + OVMF, điều khiển qua QMP (hiện dùng monitor HMP qua `socat`) | không |
| T1.2 | Đọc báo cáo serial, giữ nguyên các điều kiện đạt/trượt hiện có, có unit test với log mẫu | T1.1 |
| T1.3 | VM test 1: boot có và không có Plymouth, tới desktop trong 120 s | T1.2. Theme `typhon-boot` trên CI phụ thuộc D6 |
| T1.4 | VM test 2: không unit hệ thống **và unit người dùng** nào lỗi (báo cáo hiện chỉ có unit hệ thống) | T1.2, sửa `typhon-live-report` |
| T1.5 | So ảnh màn hình theo "needle" (vùng cắt + ngưỡng), kiểm dock và Island | T1.1 |
| T1.6 | VM test 3: cài lên đĩa ảo, boot lại hai lần | **bị chặn**: ISO chỉ là bản live, chưa có trình cài (`BUILD-ISO.md`) |
| T1.7 | Chạy hằng đêm, xuất báo cáo (kết quả, ảnh, serial log, manifest) | T1.2, B1.5, workflow có trên `main` |

GitHub chạy `schedule` [trên nhánh mặc định](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows), nên báo cáo hằng đêm chỉ có sau khi workflow được merge vào `main`.

## 6. Thứ tự

```
B1.3, T1.1 → T1.2 → T1.3, T1.4, T1.5          (làm được ngay, không đụng script build)
luồng chính commit → B1.1 → B1.2 → B1.5 → B1.6 → B1.7
B1.5 + T1.2 → T1.7 (cần merge main)
trình cài lên đĩa → T1.6
```

Phụ thuộc vào M1: gói `typhon-desktop` (B2) dựng được, ISO 1.0.1 boot được. M3 cần T1 để chạy VM test 4.

M1 cũng ghi "VM test 1–3 đạt", nên T1.6 đang chặn cả M1 lẫn M2.

## 7. Câu hỏi cho chủ dự án

**Đã duyệt ngày 13/12/2026:** làm theo mọi đề xuất dưới đây và đề xuất giữ script bash ở mục 4.
Đã làm: B1.1, B1.2, B1.3, B1.4 (trừ việc đăng release chứa ảnh), B1.5, B1.6. Job `reproducible`
của B1.5 chưa chạy trên CI. `typhon-vmtest`: xong T1.1 đến T1.5, workflow đã có lịch hằng đêm
(T1.7) nhưng chỉ chạy khi lên `main`. Còn B1.7 và T1.6.

1. **Trình cài lên đĩa:** làm trong M1/M2 (ví dụ trình cài của Ubuntu hoặc Calamares, cần đánh giá), hay dời VM test 3 sang sau? Đề xuất: dời, và ghi rõ 1.0.1 là bản live.
2. **Chrome:** (a) lưu sẵn một `.deb` kèm SHA-256, (b) loại khỏi phép so manifest, (c) bỏ khỏi ISO. Đề xuất (b): vẫn nhận bản vá bảo mật của Chrome.
3. **Logo, hình nền, Plymouth:** đưa vào Git LFS, hay tải từ một release có SHA-256? Đề xuất release có SHA-256.
4. **Merge `main`** để có lịch chạy hằng đêm: khi nào?
