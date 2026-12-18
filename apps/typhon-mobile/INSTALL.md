# APK Build Guide

## Prerequisites
- Node.js v18+ (installed: v24.18.0)  
- npm (installed: 11.16.0)
- Android SDK (for APK build)
- Expo CLI

## Setup

```bash
cd "C:\Users\Phuc\typhon linux\src\apps\typhon-mobile"
npm install
npx expo-cli login  # Optional - for cloud build
```

## Build APK

**Option 1 - Local (need Android SDK):**
```bash
npm run build:android
# Output: dist/typhon-control.apk
```

**Option 2 - Cloud (via EAS):**
```bash
npm run build
# No Android SDK needed, builds in cloud
```

## Install on Phone

```bash
# Via USB
adb install dist/typhon-control.apk

# Or scan QR code from Expo
npx expo start
# Scan with Expo Go app
```

## Development

```bash
npm start
# Open in Expo Go or Android simulator
```
