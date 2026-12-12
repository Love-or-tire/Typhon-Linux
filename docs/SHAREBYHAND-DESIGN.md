# ShareByHand: hiện trạng, lỗi đã sửa và thiết kế đích kiểu Huawei Share

Tài liệu này mổ xẻ ShareByHand (chia sẻ tệp/liên kết bằng cử chỉ tay, giống AirDrop) trên ba nền tảng, liệt kê lỗi bảo mật và độ tin cậy kèm `file:dòng`, ghi lại các bản vá đã đưa vào repo, rồi đề xuất thiết kế đích ngang Huawei Share với lộ trình theo từng giai đoạn.

Quy ước nguồn:
- `main.rs (cũ)` là `core/build/rust-core/typhon-airdrop-byhand/src/main.rs` ở commit HEAD của nhánh `fix/bot-and-flash-scripts`, trước bản vá. `main.rs (mới)` là bản đã vá trong working tree.
- `airdropd.rs`, `airshare.py` là bản sao lưu ở `build-src/.gemini/antigravity/scratch/` (chỉ đọc).
- APK là `sharebyhand/bin/ShareByHand.apk`, sha256 `73817823…1b5a`. Tệp `AirDropByHand.apk` trùng hash nên là cùng một bản. Mọi thông tin APK lấy từ việc giải mã `AndroidManifest.xml` (AXML) và quét bytecode `classes.dex`: chuỗi `const-string`, lời gọi `invoke-*` và hằng số theo từng method. Không có mã nguồn, nên phần nào là **suy luận** từ thứ tự lời gọi sẽ được ghi rõ.
- EXE là `sharebyhand/bin/ShareByHand-Windows.exe`, sha256 `388436406a…36ac`. Thông tin lấy từ chuỗi ASCII trong tệp.
- ISO là `iso/typhon-1.0.0-amd64.iso`, đọc trực tiếp `casper/filesystem.squashfs` (offset 12419072) bằng PySquashfsImage.

---

## 1. Giao thức hiện tại

### 1.1 Tổng quan các thành phần

| Thành phần | Ở đâu | Vai trò |
|---|---|---|
| Daemon Linux (Rust, không dùng crate ngoài) | `core/build/rust-core/typhon-airdrop-byhand` | HTTP :5890, UDP discovery :5891, theo dõi clipboard, `adb reverse`, bật worker camera |
| Worker camera (Python, MediaPipe) | `core/share/typhon/airdrop-byhand/airdrop-cam.py` | Chạy theo yêu cầu ~30 s, nhận dạng "xòe 5 ngón" / "nắm tay", báo về daemon qua `POST /api/cam-event` |
| Bản cũ: `airdropd.rs`, `airshare.py` | backup | Cùng giao thức. `airshare.py` gộp cả camera vào một tiến trình |
| App Android | APK `vn.typhon.airdrop` 1.0.0 (versionCode 6, minSdk 29, targetSdk 35), class trong `vn.isle.connect.*` | Khám phá PC, ghép đôi, gửi/nhận, nhận dạng tay trên điện thoại, server ngang hàng :5892, BLE |
| App Windows (Rust) | `ShareByHand-Windows.exe` | Bản tương đương daemon Linux trên Windows |
| Cài đặt | `core/build/settings/typhon_island_settings.py` | Sửa `~/.config/typhon/airdrop-byhand.json`, gọi `/api/status`, `/api/pc-start-send`, `/api/pc-stop-cam` |

### 1.2 Khám phá thiết bị (discovery)

- **UDP broadcast.** Điện thoại gửi chuỗi `AIRDROP_BYHAND_DISCOVER` tới `255.255.255.255:5891` và tới địa chỉ broadcast của từng interface (`LanDiscovery.discoverPc`/`discoverAllPeers`: `NetworkInterface.getInterfaceAddresses → getBroadcast`, hằng `5891`, socket timeout 650 ms và 450 ms). PC trả JSON `{"host","port":5890,"name","service"}`. Xem `main.rs (cũ)` dòng 709–733. Daemon cũ còn nhận `TYPHON_AIRDROP_DISCOVER` và `ISLE_AIRSHARE_DISCOVER` (`airdropd.rs:555-556`, `airshare.py:187`).
- **USB.** Trước khi broadcast, app thử `http://127.0.0.1:5890` và gắn nhãn " (USB)". Đường này hoạt động vì daemon chạy `adb reverse tcp:5890 tcp:5890` mỗi 8 giây (`main.rs (cũ)` 736–745).
- **Điện thoại với điện thoại.** `AirDropCamService.broadcastPhoneFistReady` gửi broadcast tới cổng 5891 một chuỗi có tiền tố `TYPHON_FIST_READY|`, IPv4 của máy, `|5892|` và khóa `my_key`. Thứ tự trường là suy luận từ thứ tự chuỗi và lời gọi. `LanDiscovery.discoverPhonePeer` nghe cổng 5891 và tách chuỗi đó.
- **BLE.** `BleProximity.sendOverBle` quét service UUID `00005890-0000-1000-8000-00805f9b34fb`, kết nối GATT rồi ghi một dòng JSON (`payloadJsonLine + "\n"`) vào characteristic `00005891-0000-1000-8000-00805f9b34fb`, chia theo MTU (`copyOfRange`). Không có mã hóa hay ghép đôi BLE. Trên Linux **không có phía nhận BLE**: không file nào trong repo nhắc tới UUID này.
- Không dùng mDNS/NSD: không có `NsdManager` trong danh sách chuỗi dex.

### 1.3 Ghép đôi (pairing)

- Android (`PairStore`, SharedPreferences `typhon_share_pairs`): `my_key` = `"phone-"` + 16 ký tự hex lấy từ UUID. Danh sách thiết bị lưu ở `devices_json` (`id`, `name`, `baseUrl`, `pairKey`).
- `LanDiscovery.pairWithDevice`: `POST {base}/api/pair?key=<my_key>`, timeout 2 s, đọc JSON `ok`, `pair_key`, `pc`, rồi lưu `PairedDevice`. Khóa `pairKey` lưu lại là khóa **do PC cấp**.
- **Suy luận:** `HandEngine.resolveOrAutoPair` gọi `discoverAllPeers` rồi `pairWithDevice` và `upsertDevice` mà không qua bước xác nhận nào. Nghĩa là app **tự ghép** với PC đầu tiên trả lời broadcast.
- **Windows EXE** có chuỗi `/api/pair`, `{"ok":false,"error":"unpaired"}`, `403 Forbidden`, `"pair_key":`, `pairs.txt`, `my-key`, `APPDATA`, `TyphonShare`. Danh sách import chỉ có `CreateWindowExW`, `ShellExecuteW`, `RegisterHotKey`, WinSock, không có API mật mã hay hộp thoại. **Suy luận:** Windows cấp khóa mà không hỏi người dùng.
- **Daemon Linux trong repo (cũ) không có `/api/pair`**: route không tồn tại nên rơi vào nhánh 404 ở `main.rs (cũ)` 699–701. Nó cũng bỏ qua `key=`. Ngược lại, **binary trong ISO 1.0.0** (`/usr/local/bin/typhon-airdrop-byhand`, 516288 byte) có chuỗi `pair_key`, `unpaired`, `.config/typhon/airdrop-pairs.txt`, `/api/wait-releas…` và component đúng `vn.typhon.airdrop/vn.isle.connect.AirDropCamService`. Tức là **mã nguồn trong git cũ hơn binary đã phát hành** (xem lỗi R1).

### 1.4 Truyền dữ liệu (HTTP/1.1 tự viết, không TLS)

| Endpoint (cổng 5890) | Ai gọi | Ý nghĩa | Nguồn |
|---|---|---|---|
| `GET /api/ping`, `/api/status` | điện thoại, cài đặt | trạng thái và `pending_files`/`pending_url` | `main.rs (cũ)` 436–458, `LanDiscovery.getStatus/pingFast` |
| `POST /api/pair?key=` | điện thoại | ghép đôi | APK, EXE, ISO binary (repo cũ: thiếu) |
| `POST /api/phone-fist?key=&url=` | điện thoại "nắm tay" | PC vào `waiting_receive` và bật camera | 510–520, `notifyPhoneFist` |
| `GET /api/wait-release` | điện thoại, long-poll 17 s | đợi PC "xòe tay", trả `transfer_now` | `LanDiscovery.waitRelease` (repo cũ: thiếu) |
| `POST /api/upload?name=&stage=1` | điện thoại | đẩy tệp (chunked, `application/octet-stream`), lưu vào `~/Downloads/AirDrop ByHand` | 622–698, `uploadUri` |
| `POST /api/open-url?url=` | điện thoại | PC mở URL bằng `xdg-open` | 597–621, `sendUrlToPc` |
| `GET /api/download?index=` | điện thoại | kéo tệp PC đang chờ gửi, lưu vào `Download/Isle Drop` | 471–509, `downloadPendingToDownloads` |
| `GET /api/ack-url` | điện thoại | xác nhận đã nhận URL | 459–470 |
| `POST /api/pc-start-send`, `/api/pc-stop-cam` | cài đặt | bật/tắt camera | 521–541 |
| `POST /api/cam-event?ev=` | worker camera | `five_receive`, `five_send`, `fist_send`, `off` | 542–596 |

Luồng **điện thoại → PC**: điện thoại nắm tay, `phone-fist`, PC bật camera, người dùng xòe tay trước webcam, `five_receive` đặt `transfer_now=true`, `wait-release` trả về, điện thoại gọi `upload` hoặc `open-url`.

Luồng **PC → điện thoại**: copy tệp/link (hoặc bấm nút thử), daemon bật camera, xòe tay (`five_send`) rồi nắm tay (`fist_send`), PC ghi nhận payload từ clipboard và đánh thức `AirDropCamService` trên điện thoại qua `adb shell am start-foreground-service`. Điện thoại gọi `status` rồi `download`/`ack-url` (qua `adb reverse` nên thấy như 127.0.0.1).

**Giao thức "Isle" (phụ, cũng nằm trong APK).** `QrScanActivity` (ML Kit barcode) quét QR chứa URL phiên dạng `http://192.168.1.8:49152/<mã-phiên>`. `IsleClient` gọi `POST api/hello` để lấy cookie `isle=`, `GET api/state` để lấy danh sách Shelf, `PUT api/upload?name=` và `GET f/<20 hex>`, với User-Agent `Isle Connect Android`. Phía PC của giao thức này không có trong repo.

### 1.5 Xác thực và mã hóa

- **Mã hóa: không có ở cả ba nền tảng.** APK đặt `usesCleartextTraffic=true` và mọi URL dựng từ `"http://"`. EXE không import thư viện mật mã nào. Daemon Linux chỉ dùng `std::net::TcpListener`.
- **Xác thực:** repo Linux cũ không có. Windows và ISO có "pair key", nhưng khóa đi trong query string HTTP rõ, nên ai nghe được mạng là lấy được khóa.

---

## 2. Lỗi bảo mật và độ tin cậy

Mức độ: **C** = nghiêm trọng, **H** = cao, **M** = trung bình, **L** = thấp. Cột "Đã sửa" chỉ phần code Linux trong repo.

### 2.1 Bảo mật

| # | Mức | Lỗi | Bằng chứng | Đã sửa |
|---|---|---|---|---|
| S1 | C | Mọi endpoint mở cho cả mạng LAN mà không xác thực. Ai cùng Wi-Fi cũng có thể đẩy tệp vào máy, bắt PC mở URL bất kỳ (lừa đảo, drive-by), tải tệp đang chờ gửi, đọc tên tệp và URL đang chờ, và **bật webcam từ xa** | `main.rs (cũ)` 435–702 không kiểm tra peer; bind `0.0.0.0` ở 780 | Có. Peer loopback luôn được tin. Peer LAN phải ghép đôi rồi mới được upload/download/open-url/ack/wait-release/phone-fist. `pc-start-send`, `pc-stop-cam`, `cam-event` chỉ nhận từ loopback. Peer chưa ghép chỉ thấy ping/status đã lược bớt (`main.rs (mới)` 760–865) |
| S2 | C | Chèn lệnh shell trên điện thoại. `adb shell` nối các tham số thành một dòng lệnh `sh` trên máy Android, và `pending_url` lấy từ clipboard được truyền nguyên văn. `is_http_url` chỉ cấm khoảng trắng nên `https://x/$(…)` hay `https://x/a;reboot` đều lọt qua | `main.rs (cũ)` 373–376, `is_http_url` 258–261; `airshare.py:159-160`; `airdropd.rs:234` | Có: `sh_quote()` ở `main.rs (mới)` 648 |
| S3 | H | Không có ràng buộc kích thước. Upload ghi tới khi hết đĩa. Với chunked, `vec![0u8; chunk_size]` cấp phát đúng con số peer khai báo, nên chỉ một dòng `ffffffffff` là cạn RAM | `main.rs (cũ)` 642–652 (chunk), 656–668 | Có: `receive_body()` đọc từng khối 64 KiB, giới hạn `max_upload_mb` (mặc định 4096), trả 413 (`main.rs (mới)` 346) |
| S4 | H | Header không giới hạn. `read_line` không có trần nên một dòng dài vô hạn làm phình bộ nhớ. Mỗi kết nối sinh một thread, không có trần | `main.rs (cũ)` 407, 420–431, 781–784 | Có: mỗi dòng tối đa 8 KiB, tối đa 64 header, tối đa 48 kết nối đồng thời (guard giảm bộ đếm kể cả khi panic) |
| S5 | H | Tự ghép đôi không cần xác nhận (TOFU mù). Máy lạ trả lời broadcast trước là trở thành đích, và tệp của điện thoại đi sang máy đó | APK: `HandEngine.resolveOrAutoPair` gọi `discoverAllPeers`, `pairWithDevice`, `upsertDevice` (**suy luận**) | Một phần: phía PC Linux nay **bắt người dùng bấm "Cho phép"** (zenity, timeout 30 s, chỉ một hộp thoại mỗi lúc) trước khi cấp `pair_key` (`confirm_pairing`, 255). Vì APK bỏ cuộc sau 2 s, hộp thoại chạy ở luồng riêng: request đầu trả 403 `pending_confirmation`, lần gọi `/api/pair` kế tiếp (cùng IP và `key`, trong 5 phút sau khi bấm Cho phép) mới nhận `pair_key`. Phía Android cần sửa app |
| S6 | H | Không mã hóa. Tệp, URL và `pair_key` đi rõ qua HTTP | APK `usesCleartextTraffic=true`; EXE không import mật mã | Không (cần giao thức mới, xem mục 4) |
| S7 | H | `AirDropCamService` là service **exported, không yêu cầu permission**, nhận extra `target_url`, `target_key`, `file_uris`, `shared_url`. **Suy luận:** app khác trên điện thoại có thể bắt ShareByHand gửi URI/URL tới một máy chủ tùy ý | Manifest: `service name=vn.isle.connect.AirDropCamService exported=true`; `onStartCommand` đọc các extra trên | Không (cần sửa APK: `exported=false` hoặc `permission` mức signature) |
| S8 | M | Server ngang hàng :5892 của điện thoại phục vụ `/api/download` cho bất kỳ ai trong LAN, không có khóa | `AirDropCamService.startPhonePeerServer` (`ServerSocket` 5892), handler có chuỗi `/api/download`, `HTTP/1.1 200 OK…octet-stream` | Không (APK) |
| S9 | M | Tự gửi "tệp mới nhất trong ~/Downloads" khi clipboard rỗng, nên có thể gửi nhầm tệp riêng tư người dùng không hề chọn | `main.rs (cũ)` 290–311 | Có: chỉ lấy tệp sửa trong 10 phút gần nhất (`main.rs (mới)` 555) |
| S10 | M | Tên tệp nhận được chưa được làm sạch đủ. `Path::file_name` đã chặn `../`, nhưng vẫn cho tên bắt đầu bằng `.` (tệp ẩn), ký tự điều khiển, tên quá 255 byte. Thêm vào đó, `unique_dest_path` rồi `File::create` bị TOCTOU và **ghi đè** nếu tệp xuất hiện giữa hai bước | `main.rs (cũ)` 628–634, 140–161. `airdropd.rs:479` và `airshare.py:300` ghi đè thẳng tệp trùng tên | Có: `sanitize_filename()` (289) và `create_unique()` (309) dùng `create_new` (O_EXCL), không đè, không theo symlink có sẵn |
| S11 | M | UDP discovery trả lời mọi nguồn, kể cả IP công cộng nếu máy nối thẳng Internet | `main.rs (cũ)` 710–729 | Có: chỉ trả lời nguồn RFC1918, link-local, ULA, loopback. TCP cũng chặn nguồn ngoài LAN |
| S12 | M | Tự mở ảnh nhận được (`auto_open_images`) đưa dữ liệu từ máy lạ vào trình giải mã ảnh | `main.rs (cũ)` 684–691 | Giảm thiểu: nay chỉ peer đã ghép mới upload được |
| S13 | L | `pair_key` so sánh chuỗi thường (lộ timing) | (mới) | Có: `ct_eq()` |
| S14 | L | Tệp ghép đôi có quyền mặc định | (mới) | Có: `~/.config/typhon/airdrop-pairs.txt` tạo với 0600 |

### 2.2 Độ tin cậy

| # | Mức | Lỗi | Bằng chứng | Đã sửa |
|---|---|---|---|---|
| R1 | C | **Mã nguồn lệch với bản phát hành.** Binary trong ISO có `/api/pair`, `wait-release`, `airdrop-pairs.txt`, component đúng, `curl`, `xclip`, nhưng `main.rs` trong git không có những thứ đó. `airdrop-cam.py` trong ISO dài 8416 byte (3D classify, thử nhiều camera, chế độ `--daemon`), khác cả bản `core/share` (4015 byte) lẫn bản backup (3707 byte) | Đọc squashfs: các chuỗi trong `/usr/local/bin/typhon-airdrop-byhand`; `airdrop-cam.py` 8416 byte | Không thể khôi phục nguồn binary. Repo nay tự có pair và wait-release tương thích APK, nhưng **cần tìm lại nguồn thật** (xem câu hỏi mở) |
| R2 | C | **Đánh thức điện thoại không bao giờ chạy**: `vn.typhon.airdrop/.AirDropCamService` được hiểu thành `vn.typhon.airdrop.AirDropCamService`, trong khi class thật là `vn.isle.connect.AirDropCamService` | `main.rs (cũ)` 368; `airshare.py:156`; `airdropd.rs:234`; manifest APK | Có: `PHONE_CAM_SERVICE` (`main.rs (mới)` 28) |
| R3 | C | **Thiếu `/api/wait-release`**. AirDropCamService long-poll endpoint này (timeout đọc 17 s) để biết khi nào được gửi. Daemon repo trả 404 | `LanDiscovery.waitRelease`; `main.rs (cũ)` không có route | Có: long-poll 15 s (`main.rs (mới)` 866) |
| R4 | C | **Thiếu `/api/pair`**, nên màn "Kết nối" trên điện thoại luôn báo "Không ghép được" | `pairWithDevice`; `main.rs (cũ)` 699 | Có (kèm xác nhận) |
| R5 | C | **ISO không có môi trường chạy camera.** Daemon chỉ tìm `.venv/bin/python` (`main.rs (cũ)` 315–331), nhưng ISO không có `/usr/share/typhon/airdrop-byhand/.venv`, và `mediapipe`, `cv2` cũng không có trong `/usr/lib/python3/dist-packages`. Script build không tạo venv (`build-typhon-iso.sh` không có chuỗi `venv`/`mediapipe`). Kết quả là cử chỉ tay chết hoàn toàn, còn daemon giữ trạng thái `sending`/`waiting_receive` mà không báo gì | Đọc squashfs | Một phần: thêm ứng viên `/usr/bin/python3`; `spawn_cam_locked` trả `false` thì về `idle` và trả `"camera":false`; worker import lỗi thì gửi `off` rồi thoát. **Vẫn cần đóng gói mediapipe/opencv** |
| R6 | H | **ISO thiếu `wl-paste`/`wl-copy`** (và `xclip`), nên clipboard watcher và `get_clipboard_payload` luôn rỗng và luồng PC → điện thoại không bao giờ có payload | squashfs: `/usr/bin/wl-paste`, `/usr/bin/wl-copy`, `/usr/bin/xclip` đều không có | Không (cần thêm gói `wl-clipboard` vào ISO) |
| R7 | H | Upload hỏng vẫn báo `ok:true` và để lại tệp cụt | `main.rs (cũ)` 656–668, 693 | Có: kiểm tra đủ byte, `sync_all`, xóa tệp nếu lỗi, trả 400/411/413 |
| R8 | H | Discovery trả về IP của default route (`connect 8.8.8.8`). Trên hotspot không có Internet thì trả `127.0.0.1`, và điện thoại sẽ gọi nhầm vào chính nó | `main.rs (cũ)` 212–221, 725 | Có: `local_ip_for(peer)` chọn IP của interface đi tới máy hỏi; ping/status dùng `stream.local_addr()` |
| R9 | M | Bind cổng lỗi thì `expect()` panic. Không có cách tắt LAN | `main.rs (cũ)` 780 | Có: log rồi `exit(1)` để systemd restart; `lan_enabled=false` thì chỉ bind 127.0.0.1 |
| R10 | M | Worker: `detect_for_video` yêu cầu timestamp tăng ngặt, mà `int(monotonic*1000)` có thể trùng nhau trong cùng 1 ms (ValueError làm worker chết). Worker cũng chỉ thử camera index 0 và không có thoát khi mất khung hình | `airdrop-cam.py` 90, 65 | Có: timestamp tăng ngặt, thử index 0–2, thoát sau ~5 s không có khung, kiểm tra `argv` |
| R11 | M | Script build copy worker từ `ISLE_SRC` (backup) thay vì bản đã sửa trong git | `build-typhon-iso.sh` 143–148 (cũ) | Có: ưu tiên `core/share/...`, cảnh báo nếu thiếu model |
| R12 | L | `airshare.py`: `int(chunk_size, 16)` hoặc `int(index)` sai định dạng ném ngoại lệ (500) | `airshare.py:230, 309` | Không (bản backup, không còn dùng) |
| R13 | L | `wl-copy file://{path}` không percent-encode, nên đường dẫn có dấu cách sinh URI sai | `main.rs (cũ)` 679–683 | Không |

### 2.3 Tương thích của bản vá với APK hiện có

APK chỉ gửi `key=` ở `/api/phone-fist` (và `/api/pair`). Vì vậy daemon mới **tin theo IP trong 30 phút** sau khi thấy một khóa hợp lệ (`TRUST_TTL`), rồi mới cho upload, download, wait-release từ IP đó. Hệ quả:

- Điện thoại → PC qua LAN vẫn chạy, theo thứ tự ghép đôi một lần (bấm Cho phép trên PC), rồi `phone-fist?key=` (được tin), rồi `wait-release`, rồi `upload`.
- Qua USB/ADB (loopback) không đổi gì.
- PC → điện thoại qua LAN thuần (không ADB) cần điện thoại đã gọi một request có khóa trong 30 phút gần nhất. Đây là một **hạn chế mới**. Có thể tạm đặt `"require_pairing": false` trong `~/.config/typhon/airdrop-byhand.json` để về hành vi cũ (không khuyến nghị).
- Tin theo IP chưa phải xác thực mạnh, vì máy khác có thể giả IP trong LAN. Đây chỉ là bước đệm trước giao thức mã hóa ở mục 4.

---

## 3. Bản vá đã đưa vào repo (chưa commit)

| Tệp | Thay đổi |
|---|---|
| `core/build/rust-core/typhon-airdrop-byhand/src/main.rs` | Ghép đôi có xác nhận (`/api/pair`), kiểm khóa và tin theo IP, phân quyền endpoint, `/api/wait-release`, `sanitize_filename` + `create_unique`, `receive_body` có giới hạn, giới hạn header và kết nối, chặn nguồn ngoài LAN, `local_ip_for`, sửa component ADB, `sh_quote`, fallback Downloads 10 phút, fallback `/usr/bin/python3`, mã HTTP đúng, cấu hình mới `lan_enabled`, `require_pairing`, `max_upload_mb` |
| `core/share/typhon/airdrop-byhand/airdrop-cam.py` | Import trễ và báo `off` khi thiếu thư viện, thử camera 0–2, timestamp tăng ngặt, thoát khi mất khung, kiểm tra `mode`/`timeout`, quote `ev` |
| `core/build/scripts/build-typhon-iso.sh` | Lấy worker từ git, cảnh báo khi thiếu `hand_landmarker.task`, ghi chú việc chưa có venv |
| `core/build/settings/typhon_island_settings.py` | Thêm công tắc "Cho phép qua Wi-Fi LAN" và "Bắt buộc ghép đôi thiết bị", giá trị mặc định khớp daemon |

Kiểm tra: `cargo check -p typhon-airdrop-byhand --target x86_64-unknown-linux-gnu` qua sạch, không cảnh báo. Hai tệp Python parse được bằng `ast`. Chưa chạy thật trên Linux.

---

## 4. Thiết kế đích kiểu Huawei Share

### 4.1 Mục tiêu trải nghiệm

1. **Thấy nhau tức thì** (dưới 1 s) khi hai thiết bị ở gần, không cần cùng Wi-Fi có Internet.
2. **Chạm hoặc cử chỉ để gửi**: xòe tay rồi nắm tay (đã có), chạm điện thoại vào cạnh laptop (NFC/BLE RSSI), hoặc kéo thả vào "Dynamic Island".
3. **Ghép đôi một lần** bằng mã PIN 6 số hoặc QR, sau đó tự tin cậy.
4. **Mã hóa đầu cuối**, khóa ghim theo thiết bị, không gửi gì dạng rõ.
5. **Truyền nhanh, nối tiếp được**: Wi-Fi Direct hoặc LAN, có resume, kiểm tra toàn vẹn.
6. **Nhiều thiết bị**: chọn đích theo hướng hoặc theo danh sách, gửi cho nhiều máy cùng lúc.
7. **Mở rộng về sau**: clipboard chung, chiếu màn hình, điều khiển chéo.

### 4.2 Kiến trúc

```
┌────────────── Typhon PC ───────────────┐        ┌──────── Android ────────┐
│ typhon-share-d (Rust, tokio)           │        │ ShareByHand app         │
│  ├─ identity: Ed25519 keypair          │        │  ├─ identity (Keystore) │
│  ├─ discovery: BLE adv + mDNS          │◀──────▶│  ├─ BLE scan/adv        │
│  ├─ session: Noise XX/IK over TCP/QUIC │◀══════▶│  ├─ Noise session       │
│  ├─ transfer: chunked, resumable       │        │  ├─ transfer            │
│  ├─ policy: trust store, prompts       │        │  └─ HandEngine (sẵn có) │
│  └─ D-Bus API ◀─ Island / Settings     │        └─────────────────────────┘
│ airdrop-cam.py (gesture, on demand)    │
└────────────────────────────────────────┘
```

- **Danh tính.** Mỗi thiết bị sinh một khóa Ed25519 lâu dài: trên PC lưu ở `~/.local/share/typhon/share/identity` (0600), trên Android trong Android Keystore. Mã thiết bị (device ID) là 8 byte đầu của SHA-256 khóa công khai.
- **Khám phá.**
  - BLE advertising: service UUID riêng (thay cho `0000589x` vay dải Bluetooth SIG), service data gồm phiên bản giao thức, cờ năng lực và *rotating ID* = HMAC(khóa chung đã ghép, khung thời gian 15 phút) để máy lạ không theo dõi được. Phía Linux dùng BlueZ qua D-Bus (crate `bluer`).
  - mDNS/DNS-SD: `_typhon-share._tcp`, TXT chỉ có `v=`, `id=` rotating và cổng. Linux dùng Avahi; Android dùng `NsdManager`.
  - Giữ UDP 5891 `AIRDROP_BYHAND_DISCOVER` trong một giai đoạn chuyển tiếp để tương thích APK cũ.
- **Ghép đôi.**
  - PIN: PC hiển thị mã 6 số trên Island. Điện thoại nhập mã. Hai bên chạy SPAKE2 (hoặc Noise `XXpsk0` với PSK suy ra từ PIN qua Argon2id) để xác thực lẫn nhau và trao khóa công khai Ed25519. Kết quả được ghim vào trust store.
  - QR: PC hiện QR chứa `typhon-share://pair?id=<pubkey-hash>&addr=<ip:port>&otk=<khóa một lần 128 bit>`. Điện thoại quét bằng `QrScanActivity` đã có, rồi bắt tay Noise `IK` với khóa ghim từ QR và `otk` làm PSK.
  - Mọi lần ghép đều cần xác nhận trên PC, giống `confirm_pairing` hiện tại nhưng dùng UI Island thay cho zenity.
- **Phiên.** Noise `IK` (biết sẵn khóa của PC) hoặc `XX`, dùng `Noise_IK_25519_ChaChaPoly_BLAKE2s` (crate `snow`, Android dùng `noise-java` hoặc Tink). Một lựa chọn khác là TLS 1.3 với chứng chỉ tự ký và pin SPKI, nhưng Noise gọn hơn và không cần PKI. Chạy trên TCP; giai đoạn sau có thể chạy trên QUIC (`quinn`) để multiplex và tránh head-of-line blocking.
- **Định dạng khung.** Mỗi khung gồm `u32 len` và một message CBOR: `Hello`, `Offer{id, files:[{name,size,sha256,mime}]}`, `Accept/Reject`, `Chunk{file, offset, data}`, `Ack{file, offset}`, `Done{file, sha256}`, `Cancel`, `Clipboard{…}`. Mỗi khung mã hóa nằm gọn trong giới hạn 64 KiB của Noise.
- **Truyền và resume.** Bên nhận ghi vào `name.part` cùng tệp sidecar `.part.json` (offset và hash từng khối 4 MiB). Khi nối lại, `Offer` mang cùng `id` thì bên nhận trả `Accept{resume_from}`. Cuối cùng so `sha256` toàn tệp, rồi `rename` nguyên tử. Giới hạn kích thước và dung lượng trống được kiểm trước khi `Accept`.
- **Đường truyền nhanh.** Mặc định là LAN. Không chung LAN thì dùng Wi-Fi Direct: Android `WifiP2pManager`, Linux `wpa_supplicant` P2P qua NetworkManager. BLE chỉ dùng để đánh thức và trao địa chỉ, không chở dữ liệu.
- **Chính sách.** Thiết bị đã ghép thì tự nhận (có tùy chọn hỏi). Thiết bị lạ không được gửi. URL chỉ nhận `http(s)` và luôn hỏi trước khi mở. Kiểu tệp thực thi (`.desktop`, `.sh`, AppImage) không bao giờ tự mở.
- **Cử chỉ.** Giữ `airdrop-cam.py` làm *bộ kích hoạt*. Cử chỉ chỉ chọn hành động, còn đích là thiết bị đã ghép gần nhất (RSSI BLE cao nhất) hoặc thiết bị được chọn trên Island. Camera chỉ bật khi có ngữ cảnh (clipboard đổi, hoặc điện thoại đã ghép báo "nắm tay"), như hiện nay.
- **API cục bộ.** Thay HTTP loopback bằng D-Bus `org.typhon.Share1` (`Send(paths)`, `Pair()`, tín hiệu `Progress`) để Island và Settings gọi. Như vậy không còn cổng TCP mở cho các tác vụ cục bộ.

### 4.3 Mô hình đe dọa

| Kẻ tấn công | Biện pháp |
|---|---|
| Máy lạ cùng Wi-Fi (quán cà phê, ký túc xá) | Không gửi/nhận khi chưa ghép; Noise chống nghe lén và giả mạo; rotating ID chống theo dõi |
| Máy lạ trả lời discovery trước (giả PC) | Khóa PC đã ghim nên bắt tay thất bại; không còn auto-pair |
| App độc trên điện thoại | Service `exported=false`, Intent nội bộ ký bằng permission `signature` |
| Tệp độc | Không tự mở; tên tệp được làm sạch; `create_new`; giới hạn kích thước |
| DoS | Giới hạn kết nối, header, tốc độ hộp thoại ghép đôi; BLE chỉ là gợi ý, không dùng để xác thực |

---

## 5. Lộ trình gắn với mã hiện có

| Giai đoạn | Phạm vi | Ánh xạ mã hiện có | Tiêu chí xong |
|---|---|---|---|
| **0. Vá nóng (đã làm trong repo)** | Xem mục 3 | `main.rs`, `airdrop-cam.py`, `build-typhon-iso.sh`, `typhon_island_settings.py` | `cargo check` sạch (đã đạt); thử trên máy thật: ghép đôi, gửi ảnh qua LAN và USB |
| **0b. Sửa đóng gói ISO** | Tạo venv `/usr/share/typhon/airdrop-byhand/.venv` có `mediapipe` và `opencv-python-headless` (hoặc gói .deb nội bộ); thêm `wl-clipboard`; cài `typhon_island_settings.py` và `.desktop` (ISO 1.0.0 thiếu cả hai) | `build-typhon-iso.sh` 139–160 | Trong squashfs có `.venv/bin/python`, `/usr/bin/wl-paste`; worker chạy được |
| **0c. Khôi phục nguồn** | Tìm nguồn Rust của binary trong ISO (có pair, curl, xclip) và nguồn APK/EXE; đưa vào git | `core/build/rust-core/`, thêm `sharebyhand/android`, `sharebyhand/windows` | Build lại ra binary tương đương |
| **1. Sửa APK** | `AirDropCamService` `exported=false`; bỏ auto-pair trong `HandEngine.resolveOrAutoPair`; gửi `key=` (hoặc header `X-Share-Key`) ở **mọi** request; server :5892 đòi khóa | `vn.isle.connect.*` | Không còn tin theo IP; có thể bỏ `TRUST_TTL` |
| **2. Danh tính + ghép đôi PIN/QR** | Ed25519 identity, trust store, SPAKE2/Noise-PSK cho PIN, QR dùng `QrScanActivity`; UI trên Island thay zenity | Thay `pairs_path()`/`confirm_pairing()` trong `main.rs`; `PairStore`/`PairSettingsActivity` trên Android | Ghép bằng PIN và QR; thu hồi thiết bị từ Settings |
| **3. Kênh mã hóa** | Noise IK trên TCP 5890 (cổng mới hoặc ALPN), khung CBOR; giữ HTTP cũ sau cờ `legacy_http` trong một phiên bản rồi gỡ | Tách `handle_client` thành `legacy.rs` và `session.rs`; chuyển sang tokio | Wireshark không thấy dữ liệu rõ; test MITM bị từ chối |
| **4. Truyền tin cậy** | Offer/Accept, resume theo offset, sha256, tiến độ hiển thị trên Island, hủy | `receive_body`/`create_unique` thành `transfer.rs` | Kéo cáp hay rớt Wi-Fi giữa chừng vẫn nối lại được; tệp 4 GB đúng hash |
| **5. Khám phá tức thì** | BLE adv/scan (BlueZ `bluer`), mDNS (Avahi), rotating ID; bỏ broadcast 5891 sau giai đoạn chuyển tiếp | Thay thread UDP trong `main()`; `BleProximity`, `LanDiscovery` trên Android | Thấy thiết bị dưới 1 s; không lộ ID cố định |
| **6. Đa thiết bị + Wi-Fi Direct** | Danh sách đích trên Island, gửi song song, chọn đích theo RSSI; P2P khi không chung LAN | `PairStore.getDevices`, Island extension | Gửi cho 2 máy cùng lúc; gửi được khi không có router |
| **7. Clipboard chung** | Đồng bộ clipboard văn bản/ảnh giữa thiết bị đã ghép (tùy chọn, hết hạn sau 2 phút) | Clipboard watcher sẵn có trong `main()` | Copy trên điện thoại, dán được trên PC |
| **8. Chiếu màn hình / điều khiển** | Chiếu điện thoại lên PC (scrcpy-like qua kênh Noise, H.264 MediaCodec), sau đó điều khiển chéo | Mới | Độ trễ dưới 100 ms trong LAN |

---

## 6. Câu hỏi mở

1. Nguồn của binary `typhon-airdrop-byhand` trong ISO 1.0.0 (có `/api/pair`, `curl`, `xclip`, `focus:chrome`) đang nằm ở đâu? Repo hiện chỉ có bản cũ hơn.
2. Định dạng `~/.config/typhon/airdrop-pairs.txt` của binary trong ISO là gì? Bản vá đọc token đầu mỗi dòng là khóa (tối thiểu 16 ký tự), nên tệp cũ có thể không tương thích.
3. Có giữ phụ thuộc `zenity` cho hộp thoại ghép đôi không (ISO 1.0.0 có `/usr/bin/zenity`), hay chuyển sang UI Island ngay?
4. Đóng gói mediapipe cho Python 3.14 (ISO dùng `/usr/bin/python3.14`): có bản wheel phù hợp không, hay chuyển nhận dạng tay sang Rust/ONNX?
5. App Windows có hỏi người dùng khi ghép đôi không? Từ chuỗi trong tệp thì không thấy dấu hiệu nào.
