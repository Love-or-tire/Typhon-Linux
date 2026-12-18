# Typhon Remote Control Setup

## Quick Start

### Build
```bash
cd services/typhon-control
cargo build --release
```

### Run
```bash
./target/release/typhon-control
```

## Access

**Web UI:** http://localhost:3000  
**WebSocket:** ws://localhost:9000 (internal)  
**Auth Token (local):** `local-dev-key`

## Architecture

| Component | Port | Purpose |
|-----------|------|---------|
| HTTP Server | 3000 | Serve phone web UI |
| WebSocket Server | 9000 | Command protocol (local-only by default) |

## Security

✓ Token-based auth (first message)  
✓ Command whitelisting (3 permission levels)  
✓ Offline command queueing (JSON persistence)  
✓ Auto-reconnect with sync  

## Permission Levels

- **Info** (1): ping, list, doctor, search
- **Install** (2): install, remove
- **Execute** (3): run, fix

## Windows & Linux

The daemon runs on **both** Windows and Linux:
- Windows: `typhon-control.exe`
- Linux: `./typhon-control`

Same binary format, same protocol.

## For Remote Access (Future)

- Requires SSH tunnel or Wireguard (not direct internet exposure)
- TLS layer recommended
- Device pairing/token rotation
- Current setup: local LAN only

## Phone Access (Same Network)

1. Open phone browser to: `http://<machine-ip>:3000`
2. Web UI connects to WebSocket (auto-reconnect)
3. Commands queue if offline, sync on reconnect

## Device Pairing

```rust
let mut auth = DeviceAuth::new_local();
let token = DeviceAuth::generate_token("my-phone");
auth.add_device(token.clone()); // Store this
```

Client sends: `{ "token": "tk_..." }`

## Testing

```bash
# Linux
cargo test -p typhon-control

# Windows
cargo test -p typhon-control
```
