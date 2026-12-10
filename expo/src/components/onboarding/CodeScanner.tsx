/** The camera, reading QR codes (CodeScanner.swift), through expo-camera. */

import { CameraView, useCameraPermissions } from 'expo-camera';
import { useEffect, useRef } from 'react';
import { ActivityIndicator, StyleSheet, View } from 'react-native';

import { useTheme } from '@/design';

import { T } from '../Text';

export default function CodeScanner({ onFound }: { onFound: (text: string) => void }) {
  const { colors } = useTheme();
  const [permission, request] = useCameraPermissions();
  const done = useRef(false);

  useEffect(() => {
    if (permission && !permission.granted && permission.canAskAgain) void request();
  }, [permission, request]);

  if (!permission || (!permission.granted && permission.canAskAgain)) {
    return (
      <View style={styles.center}>
        <ActivityIndicator color={colors.dim} />
      </View>
    );
  }
  if (!permission.granted) return <Unavailable />;
  return (
    <View style={styles.fill}>
      <CameraView
        style={StyleSheet.absoluteFill}
        facing="back"
        barcodeScannerSettings={{ barcodeTypes: ['qr'] }}
        onBarcodeScanned={(result) => {
          if (done.current) return;
          done.current = true;
          onFound(result.data);
        }}
      />
      <View pointerEvents="none" style={styles.center}>
        <View style={styles.frame} />
      </View>
    </View>
  );
}

export function Unavailable() {
  return (
    <View style={[styles.center, { padding: 32, gap: 12 }]}>
      <T variant="title3" weight="semibold">
        The camera isn&apos;t available
      </T>
      <T tone="dim" style={{ textAlign: 'center' }}>
        Allow the camera for Bedussi in Settings, or enter the hub manually.
      </T>
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1, borderRadius: 24, overflow: 'hidden' },
  center: { ...StyleSheet.absoluteFill, alignItems: 'center', justifyContent: 'center' },
  frame: { width: 220, height: 220, borderRadius: 28, borderWidth: 3, borderColor: 'rgba(255,255,255,0.85)' },
});
