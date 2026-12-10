/**
 * Pairing by hand: the hub's address and its 6-digit code, then a look at
 * the hub's certificate check before anything is trusted (ManualPairSheet.swift).
 */

import { useRef, useState, type ComponentRef } from 'react';
import { Pressable, StyleSheet, TextInput, View } from 'react-native';

import { numeral, text, useTheme } from '@/design';
import { usePairing, type HubCheck } from '@/hub/pairing';

import { Panel } from '../Glass';
import { Row } from '../Row';
import { Sheet } from '../Sheet';
import { Caps, T } from '../Text';

import { PairButton } from './PairButton';

const codeLength = 6;

/** An IP address or host name, with an optional port. */
export function isHubAddress(value: string): boolean {
  return /^(\[[0-9a-fA-F:]+\]|[A-Za-z0-9.-]+)(:\d{1,5})?$/.test(value.trim()) && value.trim().length > 0;
}

export function ManualPairSheet({ visible, onClose }: { visible: boolean; onClose: () => void }) {
  const { colors } = useTheme();
  const pairing = usePairing();
  const [address, setAddress] = useState('');
  const [code, setCode] = useState('');
  const [identity, setIdentity] = useState<HubCheck | null>(null);
  const [isLooking, setLooking] = useState(false);
  const [isPairing, setPairing] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const codeField = useRef<ComponentRef<typeof TextInput>>(null);

  const [wasVisible, setWasVisible] = useState(visible);
  if (wasVisible !== visible) {
    setWasVisible(visible);
    if (!visible) {
      setIdentity(null);
      setProblem(null);
    }
  }

  const isReady = isHubAddress(address) && code.length === codeLength;

  const look = async () => {
    setProblem(null);
    setLooking(true);
    try {
      setIdentity(await pairing.checkHub(address.trim()));
    } catch (e) {
      setProblem(e instanceof Error ? e.message : String(e));
    } finally {
      setLooking(false);
    }
  };

  const pair = async () => {
    setPairing(true);
    try {
      await pairing.pairWithShortCode(address.trim(), code);
      onClose();
    } catch (e) {
      setIdentity(null);
      setProblem(e instanceof Error ? e.message : String(e));
    } finally {
      setPairing(false);
    }
  };

  const field = [text('body'), styles.field, { color: colors.ink }];

  return (
    <Sheet visible={visible} title={identity ? 'Check the hub' : 'Enter manually'} onCancel={onClose}>
      {identity ? (
        <>
          <View style={styles.check}>
            <Caps>{identity.name}</Caps>
            <T style={[numeral(44), { color: colors.ink }]} accessibilityLabel={identity.fingerprint.split('').join(' ')}>
              {identity.fingerprint}
            </T>
            <T variant="subheadline" tone="dim">
              Pair only if your hub shows the same check.
            </T>
          </View>
          <View style={{ paddingTop: 24 }}>
            <PairButton title={isPairing ? 'Pairing' : 'Pair'} busy={isPairing} disabled={isPairing} onPress={() => void pair()} />
          </View>
          <Pressable
            style={styles.link}
            onPress={() => {
              setIdentity(null);
              setProblem("That wasn't your hub. Check the address.");
            }}
            accessibilityRole="button"
          >
            <T variant="subheadline" weight="medium">
              It&apos;s different
            </T>
          </Pressable>
        </>
      ) : (
        <>
          <Panel>
            <Row
              title="Address"
              showsLine={false}
              trailing={
                <TextInput
                  value={address}
                  onChangeText={setAddress}
                  placeholder="10.0.0.5"
                  placeholderTextColor={colors.faint}
                  style={field}
                  autoCapitalize="none"
                  autoCorrect={false}
                  keyboardType="url"
                  returnKeyType="next"
                  autoFocus={visible}
                  onSubmitEditing={() => codeField.current?.focus()}
                  accessibilityLabel="Address"
                />
              }
            />
            <Row
              title="Code"
              trailing={
                <TextInput
                  ref={codeField}
                  value={code}
                  onChangeText={(t) => setCode(t.replace(/\D/g, '').slice(0, codeLength))}
                  placeholder="6 digits"
                  placeholderTextColor={colors.faint}
                  style={[field, { fontVariant: ['tabular-nums'] }]}
                  keyboardType="number-pad"
                  textContentType="oneTimeCode"
                  autoComplete="one-time-code"
                  maxLength={codeLength}
                  accessibilityLabel="Code"
                />
              }
            />
          </Panel>
          {problem ? (
            <T variant="subheadline" tone="warm" style={styles.problem}>
              {problem}
            </T>
          ) : null}
          <View style={{ paddingTop: 24 }}>
            <PairButton title={isLooking ? 'Finding the hub' : 'Continue'} busy={isLooking} disabled={!isReady || isLooking} onPress={() => void look()} />
          </View>
        </>
      )}
    </Sheet>
  );
}

const styles = StyleSheet.create({
  field: { flex: 1, textAlign: 'right', paddingVertical: 8, minWidth: 120 },
  check: { alignItems: 'center', gap: 8, paddingTop: 24 },
  problem: { paddingTop: 12, paddingHorizontal: 20 },
  link: { minHeight: 44, alignItems: 'center', justifyContent: 'center', marginTop: 8 },
});
