/** The camera in a sheet, for the hub's pairing code (ScanSheet.swift). */

import type { ComponentType } from 'react';
import { View } from 'react-native';

import { native } from '../native';
import { Sheet } from '../Sheet';
import { T } from '../Text';

type Scanner = ComponentType<{ onFound: (text: string) => void }>;

// eslint-disable-next-line @typescript-eslint/no-require-imports -- loaded only when this build has the native module
const Live: Scanner | null = native.camera ? (require('./CodeScanner') as { default: Scanner }).default : null;

/** A build without the camera module. */
function Unavailable() {
  return (
    <View style={{ flex: 1, alignItems: 'center', justifyContent: 'center', padding: 32, gap: 12 }}>
      <T variant="title3" weight="semibold">
        The camera isn&apos;t available
      </T>
      <T tone="dim" style={{ textAlign: 'center' }}>
        Enter the hub manually instead.
      </T>
    </View>
  );
}

export function ScanSheet({ visible, onFound, onCancel }: { visible: boolean; onFound: (text: string) => void; onCancel: () => void }) {
  return (
    <Sheet visible={visible} title="Scan the pairing code" onCancel={onCancel} scroll={false}>
      <View style={{ flex: 1, marginTop: 8 }}>{visible ? Live ? <Live onFound={onFound} /> : <Unavailable /> : null}</View>
    </Sheet>
  );
}
