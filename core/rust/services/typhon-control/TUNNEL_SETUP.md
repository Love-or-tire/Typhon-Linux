# Remote Access via Tunnel (4G/Internet)

## Problem

Phone on school field (4G) cannot directly reach `http://<home-ip>:3000` because:
- Home router doesn't expose ports to internet
- Home IP changes (dynamic)
- Security risk (no TLS by default)

## Solution: WireGuard Tunnel

### Setup on Home Machine (Windows/Linux)

```bash
# 1. Install WireGuard
# Windows: https://www.wireguard.com/install/
# Linux: sudo apt install wireguard

# 2. Generate keypair
wg genkey | tee privatekey | wg pubkey > publickey

# 3. Create config (~/.config/wireguard/wg0.conf)
[Interface]
PrivateKey = <your-privatekey>
Address = 10.0.0.1/24
ListenPort = 51820

[Peer]
PublicKey = <phone-publickey>
AllowedIPs = 10.0.0.2/32

# 4. Enable WireGuard
sudo wg-quick up wg0

# 5. Access via tunnel
# Phone connects to WireGuard, then:
# http://10.0.0.1:3000
```

### Setup on Phone

1. Install WireGuard app
2. Create peer config:
```
[Interface]
PrivateKey = <phone-privatekey>
Address = 10.0.0.2/24
DNS = 8.8.8.8

[Peer]
PublicKey = <home-publickey>
AllowedIPs = 10.0.0.1/32
Endpoint = <home-public-ip>:51820
PersistentKeepalive = 25
```

3. Connect to WireGuard
4. Access: `http://10.0.0.1:3000`

## Alternative: Reverse Proxy Tunnel

If WireGuard is unavailable:

### Using SSH Tunnel (less secure, requires SSH access)

```bash
# On phone/computer:
ssh -R 3000:localhost:3000 user@home-machine

# Then access locally on home machine:
# http://localhost:3000
```

### Using ngrok (requires internet service)

```bash
# On home machine:
ngrok http 3000

# Get public URL from ngrok
# Share URL with phone
# Access: https://<ngrok-url>
```

## Security Notes

- **WireGuard**: Encrypted, peer-based, requires key exchange
- **SSH Tunnel**: Encrypted but requires shell access
- **ngrok**: Easiest but adds third-party service
- **NEVER** expose port directly to internet without TLS

## Recommended Setup for Phúc

1. **At home**: Run typhon-control, establish WireGuard
2. **On phone**: Connect to WireGuard VPN
3. **At school**: Phone uses 4G, connects to WireGuard tunnel first
4. **Result**: Secure tunnel to home network, access `http://10.0.0.1:3000`

## Testing 4G Connection

```bash
# Home machine
./typhon-control
# Shows: Device Token: tk_xxxx

# Phone (over 4G, with WireGuard)
1. Open WireGuard → Connect
2. Open browser → http://10.0.0.1:3000
3. Enter token: tk_xxxx
4. Test commands
5. Disconnect network → Offline queue
6. Reconnect → Sync commands
```

## Future: TLS + Proper Reverse Proxy

For production:
- Add TLS support (hyper-rustls)
- Use Caddy/Nginx reverse proxy
- Implement proper device pairing flow
- Rate limiting on WebSocket
