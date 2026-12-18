# Typhon Remote Control APK

React Native app để điều khiển máy tính từ điện thoại qua WebSocket + WireGuard tunnel.

## Build

```bash
npm install
npm run build:android  # Build APK
```

## Features

✅ Quét QR code để kết nối  
✅ Điều khiển máy từ xa qua WireGuard 4G  
✅ Offline command queue  
✅ Heartbeat connection  
✅ Exponential backoff reconnect  

## Setup

1. Scan QR code trên máy (http://localhost:3000/api/qr)
2. Auto fill token + device ID
3. Connect & control

## Development

```bash
npm start
npm run android  # Run on Android simulator
```
