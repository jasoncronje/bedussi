/** Pairs with a hub from its QR code, or by hand (OnboardingView.swift). */

import { useState } from 'react';
import { Pressable, ScrollView, StyleSheet, View, useWindowDimensions } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { Dialog } from '@/components/Dialog';
import { ManualPairSheet } from '@/components/onboarding/ManualPairSheet';
import { PairButton } from '@/components/onboarding/PairButton';
import { ScanSheet } from '@/components/onboarding/ScanSheet';
import { Wordmark } from '@/components/onboarding/Wordmark';
import { Ground } from '@/components/Sky';
import { T } from '@/components/Text';
import { moods } from '@/design';
import { useDemoBed } from '@/dev/MockHub';
import { usePairing } from '@/hub/pairing';

export default function Onboarding() {
  const insets = useSafeAreaInsets();
  const { height } = useWindowDimensions();
  const pairing = usePairing();
  const demo = useDemoBed();
  const [isScanning, setScanning] = useState(false);
  const [isEntering, setEntering] = useState(false);
  const [isPairing, setPairing] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const pair = async (text: string) => {
    setScanning(false);
    const url = text.trim();
    if (!url.startsWith('bedussi://')) {
      setError('That is not a Bedussi pairing code.');
      return;
    }
    setPairing(true);
    try {
      await pairing.pairFromQr(url);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setPairing(false);
    }
  };

  return (
    <View style={styles.fill}>
      <Ground mood={moods.cool} />
      <ScrollView contentContainerStyle={{ minHeight: height, paddingTop: insets.top, paddingBottom: insets.bottom + 24 }} bounces={false}>
        <View style={styles.column}>
          <View style={{ paddingTop: 84 }} accessibilityRole="header" accessibilityLabel="Bedussi">
            <Wordmark width={208} />
          </View>
          <T variant="title3" tone="dim" style={{ paddingTop: 16 }}>
            Sleep on your own network.
          </T>
          <View style={{ flex: 1, minHeight: 48 }} />
          <PairButton
            title={isPairing ? 'Pairing' : 'Scan pairing code'}
            symbol="qrcode.viewfinder"
            busy={isPairing}
            disabled={isPairing}
            onPress={() => setScanning(true)}
          />
          <View style={styles.links}>
            {demo ? (
              <Pressable onPress={demo} style={styles.link} accessibilityRole="button">
                <T variant="subheadline" weight="medium">
                  Try the demo bed
                </T>
              </Pressable>
            ) : (
              <View />
            )}
            <Pressable onPress={() => setEntering(true)} disabled={isPairing} style={styles.link} accessibilityRole="button">
              <T variant="subheadline" weight="medium">
                Enter manually
              </T>
            </Pressable>
          </View>
        </View>
      </ScrollView>
      <ScanSheet visible={isScanning} onCancel={() => setScanning(false)} onFound={(text) => void pair(text)} />
      <ManualPairSheet visible={isEntering} onClose={() => setEntering(false)} />
      <Dialog visible={error !== null} title="Couldn't pair" message={error} onDismiss={() => setError(null)} actions={[{ title: 'OK', cancel: true, onPress: () => {} }]} />
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  column: { flex: 1, width: '100%', maxWidth: 560, alignSelf: 'center', paddingHorizontal: 16 },
  links: { flexDirection: 'row', justifyContent: 'space-between', paddingTop: 16 },
  link: { minHeight: 44, justifyContent: 'center' },
});
