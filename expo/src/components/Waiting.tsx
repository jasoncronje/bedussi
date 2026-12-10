/** While the hub's first state is on its way, or the hub can't be reached (ConnectedView.swift). */

import { ActivityIndicator, StyleSheet, View } from 'react-native';

import { moods, useTheme } from '@/design';
import { useHub } from '@/hub/context';

import { Action } from './Row';
import { Ground } from './Sky';
import { T } from './Text';

export function Waiting() {
  const { colors } = useTheme();
  const { connection, unpair } = useHub();
  return (
    <View style={styles.fill}>
      <Ground mood={moods.neutral} />
      {connection === 'offline' ? (
        <>
          <T variant="title3" weight="semibold">
            Can&apos;t reach the hub
          </T>
          <T tone="dim" style={{ textAlign: 'center' }}>
            Check that the phone is on the same network as the hub.
          </T>
          <ActivityIndicator color={colors.dim} />
          <Action title="Forget this hub" onPress={() => void unpair()} />
        </>
      ) : (
        <>
          <ActivityIndicator color={colors.dim} />
          <T tone="dim">Connecting to the hub</T>
        </>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: 16, padding: 32 },
});
