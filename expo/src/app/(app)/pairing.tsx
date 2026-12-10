/**
 * A one-time QR code another phone scans to join this bed, and the same
 * pairing as an address and 6 digits to type (PairingCodeView.swift).
 */

import { fingerprintCheck, parsePairingUrl } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { useEffect, useState, type ReactNode } from 'react';
import { ActivityIndicator, StyleSheet, View } from 'react-native';
import { toQR } from 'toqr';

import { Panel } from '@/components/Glass';
import { Row } from '@/components/Row';
import { SheetScreen } from '@/components/Sheet';
import { T } from '@/components/Text';
import { useHub } from '@/hub/context';
import { useTheme } from '@/design';

interface Link {
  url: string;
  address: string;
  shortCode: string;
  check: string;
}

export default function PairingCode() {
  const { client } = useHub();
  const { colors } = useTheme();
  const [link, setLink] = useState<Link | null>(null);
  const [error, setFailure] = useState<string | null>(null);
  const failure = client ? error : 'The demo bed has nothing to pair.';

  useEffect(() => {
    if (!client) return;
    let live = true;
    client
      .createPairingCode()
      .then((reply) => {
        if (!live) return;
        const parsed = parsePairingUrl(reply.url);
        setLink({
          url: reply.url,
          address: parsed ? (parsed.port === 8790 ? parsed.host : `${parsed.host}:${parsed.port}`) : '',
          shortCode: reply.shortCode,
          check: parsed ? fingerprintCheck(parsed.fp) : '',
        });
      })
      .catch((e: unknown) => live && setFailure(e instanceof Error ? e.message : String(e)));
    return () => {
      live = false;
    };
  }, [client]);

  const done = () => (router.canGoBack() ? router.back() : router.replace('/settings'));
  const mono = { color: colors.ink, fontVariant: ['tabular-nums' as const] };

  return (
    <SheetScreen title="Pair another phone" onCancel={done} confirm={{ title: 'Done', onPress: done }}>
      <View style={styles.column}>
        {link ? (
          <>
            <QRCode text={link.url} />
            <Panel style={{ width: '100%', maxWidth: 292 }}>
              <Row title="Address" showsLine={false} trailing={<T style={mono} selectable>{link.address}</T>} />
              <Row title="Code" trailing={<T style={mono} selectable>{link.shortCode}</T>} />
              <Row title="Check" trailing={<T style={mono} selectable>{link.check}</T>} />
            </Panel>
          </>
        ) : failure ? (
          <T tone="dim" style={{ textAlign: 'center' }}>
            {failure}
          </T>
        ) : (
          <ActivityIndicator color={colors.dim} />
        )}
      </View>
    </SheetScreen>
  );
}

/** The link as a QR code: black modules on a white card, drawn with views. */
function QRCode({ text }: { text: string }) {
  const modules = toQR(text);
  const count = Math.round(Math.sqrt(modules.length));
  const size = 260;
  const cell = size / count;
  const rows: ReactNode[] = [];
  for (let y = 0; y < count; y++) {
    const runs: ReactNode[] = [];
    let x = 0;
    while (x < count) {
      const dark = modules[y * count + x] === 1;
      let end = x;
      while (end < count && (modules[y * count + end] === 1) === dark) end++;
      runs.push(<View key={x} style={{ width: (end - x) * cell, height: cell, backgroundColor: dark ? '#000' : '#fff' }} />);
      x = end;
    }
    rows.push(
      <View key={y} style={{ flexDirection: 'row' }}>
        {runs}
      </View>,
    );
  }
  return (
    <View style={styles.qr} accessibilityLabel="Pairing code" accessibilityRole="image">
      {rows}
    </View>
  );
}

const styles = StyleSheet.create({
  column: { alignItems: 'center', gap: 20, paddingTop: 24 },
  qr: { padding: 16, backgroundColor: '#fff', borderRadius: 12 },
});
