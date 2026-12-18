# Quick APK Build (QR Scan Setup)

## Setup Phase (10 minutes)

### 1. Install Node.js
- Download: https://nodejs.org/ (LTS)
- Install, restart terminal

### 2. Create Expo Project

```bash
cd "C:\Users\Phuc\typhon linux\src\core\rust\services\typhon-control"
npx create-expo-app typhon-mobile
cd typhon-mobile
npm install expo-camera
npm install expo-barcode-scanner
```

### 3. Create App.js

Replace `App.js` with:

```javascript
import React, { useState, useRef } from 'react';
import { View, Text, TouchableOpacity, ActivityIndicator, StyleSheet } from 'react-native';
import { CameraView, useCameraPermissions } from 'expo-camera';
import { WebView } from 'react-native-webview';

const APP_NAME = 'Typhon Control';

export default function App() {
  const [scanned, setScanned] = useState(false);
  const [connection, setConnection] = useState(null);
  const [permission, requestPermission] = useCameraPermissions();
  const webViewRef = useRef(null);

  const handleBarCodeScanned = ({ type, data }) => {
    setScanned(true);
    
    // Parse: typhon-control://10.0.0.1:9000?token=tk_xxx&device=typhon-xxx
    try {
      const url = new URL(data);
      const host = url.hostname;
      const port = url.port || '9000';
      const token = url.searchParams.get('token');
      
      if (token && host) {
        setConnection({
          url: `http://${host}:${port}`,
          token: token,
        });
      }
    } catch (e) {
      console.error('Invalid QR code');
      setTimeout(() => setScanned(false), 3000);
    }
  };

  if (connection) {
    return (
      <WebViewApp url={connection.url} token={connection.token} />
    );
  }

  if (!permission) {
    return <View style={styles.container}><Text>No camera permission</Text></View>;
  }

  if (!permission.granted) {
    return (
      <View style={styles.container}>
        <Text style={styles.title}>📱 Typhon Control</Text>
        <TouchableOpacity
          style={styles.button}
          onPress={requestPermission}
        >
          <Text style={styles.buttonText}>Grant Camera Permission</Text>
        </TouchableOpacity>
      </View>
    );
  }

  return (
    <View style={styles.container}>
      <CameraView
        style={styles.camera}
        onBarcodeScanned={scanned ? undefined : handleBarCodeScanned}
        barcodeScannerSettings={{
          barcodeTypes: ['qr'],
        }}
      >
        <View style={styles.overlay}>
          <Text style={styles.overlayText}>📱 Quét mã QR</Text>
          <View style={styles.scanBox} />
        </View>
      </CameraView>
      {scanned && (
        <TouchableOpacity
          style={styles.scanButton}
          onPress={() => setScanned(false)}
        >
          <Text style={styles.buttonText}>Quét lại</Text>
        </TouchableOpacity>
      )}
    </View>
  );
}

function WebViewApp({ url, token }) {
  const injectedJS = `
    window.deviceToken = '${token}';
    localStorage.setItem('typhon-token', '${token}');
    window.location.href = window.location.href;
  `;

  return (
    <WebView
      ref={webViewRef}
      source={{ uri: url }}
      injectedJavaScript={injectedJS}
      startInLoadingState
      renderLoading={() => (
        <View style={styles.loader}>
          <ActivityIndicator size="large" color="#667eea" />
        </View>
      )}
      scalesPageToFit={true}
      javaScriptEnabled={true}
    />
  );
}

const styles = StyleSheet.create({
  container: {
    flex: 1,
    justifyContent: 'center',
    alignItems: 'center',
    backgroundColor: '#fff',
  },
  camera: {
    flex: 1,
    width: '100%',
  },
  overlay: {
    flex: 1,
    justifyContent: 'center',
    alignItems: 'center',
    backgroundColor: 'rgba(0,0,0,0.3)',
  },
  overlayText: {
    color: 'white',
    fontSize: 24,
    fontWeight: 'bold',
    marginBottom: 32,
  },
  scanBox: {
    width: 250,
    height: 250,
    borderWidth: 3,
    borderColor: '#667eea',
    borderRadius: 12,
  },
  button: {
    backgroundColor: '#667eea',
    paddingHorizontal: 24,
    paddingVertical: 12,
    borderRadius: 8,
    marginTop: 16,
  },
  buttonText: {
    color: 'white',
    fontWeight: '600',
    fontSize: 16,
  },
  scanButton: {
    position: 'absolute',
    bottom: 32,
    left: 16,
    right: 16,
    backgroundColor: '#667eea',
    paddingVertical: 12,
    borderRadius: 8,
    alignItems: 'center',
  },
  title: {
    fontSize: 28,
    fontWeight: 'bold',
    marginBottom: 32,
    color: '#111',
  },
  loader: {
    flex: 1,
    justifyContent: 'center',
    alignItems: 'center',
  },
});
```

### 4. Install WebView

```bash
npm install react-native-webview
```

### 5. Build APK

**Option A: EAS Build (Recommended)**
```bash
npm install -g eas-cli
eas login
eas build --platform android
```

**Option B: Expo CLI**
```bash
expo build:android
```

## Usage

1. **On phone:** Download & install APK
2. **Open app → Camera opens**
3. **Point at QR code on home machine screen**
4. **Scan → Automatically connects & logs in**
5. **Control machine from anywhere!**

## QR Code Content

```
typhon-control://10.0.0.1:9000?token=tk_xxxx&device=typhon-xxxx
```

Encodes:
- Server address (10.0.0.1 via WireGuard)
- Port (9000)
- Device token (auto-filled)
- Device ID (reference)

## Features

✓ QR scan setup (no manual typing)
✓ Auto-login with token
✓ Loads web UI in WebView
✓ Offline queue survives (web UI handles it)
✓ Auto-reconnect (web UI handles it)
✓ Full access to all commands

## If QR scan fails

1. Manual entry in web UI: http://10.0.0.1:3000
2. Paste token manually
3. Use normally

## APK Size

- Release: ~40 MB
- Compressed: ~25 MB
