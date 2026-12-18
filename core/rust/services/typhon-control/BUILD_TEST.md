# Build & Test Checklist

## Prerequisites

- Rust 1.70+: https://rustup.rs/
- For Windows: Visual Studio Build Tools or MSVC
- For Linux: standard build tools

## Build Steps

### Windows

```powershell
cd "C:\Users\Phuc\typhon linux\src\core\rust"
cargo build --release -p typhon-control

# Output: target/release/typhon-control.exe
```

### Linux

```bash
cd ~/typhon-linux/src/core/rust
cargo build --release -p typhon-control

# Output: target/release/typhon-control
```

## Run & Test

### 1. Start Daemon

**Windows:**
```powershell
.\target\release\typhon-control.exe
```

**Linux:**
```bash
./target/release/typhon-control
```

Expected output:
```
[INFO] Starting Typhon Remote Control Daemon
[INFO] Device ID: typhon-xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx
[INFO] Device Token: tk_xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
[INFO] Listening on WebSocket: ws://0.0.0.0:9000
[INFO] Web UI available at: http://0.0.0.0:3000
```

### 2. Local Test

1. Open browser: `http://localhost:3000`
2. When prompted, enter Device Token from above
3. Test buttons:
   - Ping → should return pong
   - List → should work
   - Doctor → should work
4. Check offline mode:
   - Disable network/close browser
   - Queue commands
   - Reconnect → commands sync

### 3. 4G Test (Real Use Case)

**Setup:**
1. Home machine running typhon-control
2. WireGuard configured (see TUNNEL_SETUP.md)
3. Phone connected to home network via WireGuard on 4G

**Test Steps:**

```
1. Phone connects to WireGuard
   → Status: "● Đã kết nối"

2. Phone enters device token
   → Status: "✓ Xác thực thành công"

3. Test ping
   → Response: pong ✓

4. Disable WireGuard (simulate network loss)
   → Status: "● Mất kết nối"
   → Send command (e.g., search "firefox")
   → Message: "Offline mode: Lệnh sẽ được gửi..."

5. Enable WireGuard
   → Status: "● Đã kết nối" + sync
   → Offline command executes ✓

6. Check config file (~/.typhon-control.json exists)
   → Contains device_id and device_token
```

## Verification Checklist

### Build Success ✓
- [ ] Windows: `typhon-control.exe` exists and runs
- [ ] Linux: `./typhon-control` exists and runs
- [ ] No cargo build errors

### Local Network ✓
- [ ] Web UI loads at `http://localhost:3000`
- [ ] Token prompt works
- [ ] Ping command returns pong
- [ ] Commands queue when offline
- [ ] Auto-reconnect works

### 4G/Remote Access ✓
- [ ] WireGuard tunnel established
- [ ] Phone can reach `http://10.0.0.1:3000` over 4G
- [ ] Token verification succeeds
- [ ] Commands execute
- [ ] Offline queue persists and syncs

### Configuration ✓
- [ ] Config file created at `~/.typhon-control.json`
- [ ] Contains unique device token (not hardcoded)
- [ ] Token changes on each fresh machine

## Troubleshooting

### "Port 3000 already in use"
```powershell
# Windows: Find process
Get-NetTCPConnection -LocalPort 3000

# Kill it or use different port in code
```

### "WebSocket connection refused"
- Check if WireGuard/tunnel is active
- Verify firewall allows port 9000
- Check Device Token is correct

### "Offline mode: Lệnh sẽ được gửi..."
- Normal when disconnected ✓
- Commands should sync when reconnected

### Auth fails
- Copy exact token from terminal output
- Clear localStorage: `localStorage.clear()` in console
- Restart browser

## Report Template (for Phúc)

```
Build Status: ✓ Windows / ✓ Linux
Local Test: ✓ Passed
4G Test: ✓ Passed

Device Token: tk_xxxxxxxxxxxxxxxxxxxx
Config Location: ~/.typhon-control.json

Can control from phone in PE class field (using WireGuard tunnel)
Offline queue works as expected
```
