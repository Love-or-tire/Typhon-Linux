import React, { useEffect, useState } from 'react';
import { StyleSheet, View, SafeAreaView } from 'react-native';
import { WebView } from 'react-native-webview';
import { CameraView, useCameraPermissions } from 'expo-camera';

export default function App() {
  const [showCamera, setShowCamera] = useState(false);
  const [permission, requestPermission] = useCameraPermissions();

  useEffect(() => {
    if (permission && !permission.granted) {
      requestPermission();
    }
  }, [permission]);

  if (!permission) {
    return <View />;
  }

  if (showCamera && permission.granted) {
    return (
      <SafeAreaView style={styles.container}>
        <CameraView
          style={styles.camera}
          facing="back"
          onBarCodeScanned={(data) => {
            const qrData = data.data;
            if (qrData.includes('typhon-control://')) {
              const url = new URL(qrData);
              const token = url.searchParams.get('token');
              const device = url.searchParams.get('device');

              if (token) {
                localStorage.setItem('typhon-token', token);
                if (device) {
                  localStorage.setItem('typhon-device', device);
                }
                setShowCamera(false);
              }
            }
          }}
        />
      </SafeAreaView>
    );
  }

  return (
    <SafeAreaView style={styles.container}>
      <WebView
        source={{ uri: 'http://localhost:3000' }}
        style={styles.webview}
        onMessage={(event) => {
          if (event.nativeEvent.data === 'open-qr-scanner') {
            setShowCamera(true);
          }
        }}
        injectedJavaScript={`
          window.openQRScanner = () => {
            window.ReactNativeWebView.postMessage('open-qr-scanner');
          };
          true;
        `}
      />
    </SafeAreaView>
  );
}

const styles = StyleSheet.create({
  container: {
    flex: 1,
  },
  webview: {
    flex: 1,
  },
  camera: {
    flex: 1,
  },
});
