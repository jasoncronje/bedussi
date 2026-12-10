/** The phones (and Macs) paired with the hub. Removing one stops its token at once (HubDevicesView.swift). */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { DeviceInfo, DevicesReply } from '@bedussi/hub-client';
import { useIsFocused } from 'expo-router';
import { useEffect, useState } from 'react';
import { ActivityIndicator, RefreshControl, StyleSheet, View } from 'react-native';

import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { dayMonth, relative } from '@/components/hub/format';
import { useHubAdmin } from '@/components/hub/useHubAdmin';
import { Action, Hairline } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { T } from '@/components/Text';
import { useNow } from '@/components/useNow';
import { iconForSymbol, sizes, spacing, useTheme, type IoniconName } from '@/design';

/** This phone first, then the most recently seen. */
function sorted(list: DevicesReply): DeviceInfo[] {
  return [...list.devices].sort((a, b) => {
    if ((a.id === list.you) !== (b.id === list.you)) return a.id === list.you ? -1 : 1;
    return (b.lastSeenMs ?? b.createdMs) - (a.lastSeenMs ?? a.createdMs);
  });
}

/** laptopcomputer and ipad have no line in icons.ts; their nearest Ionicons stand in. */
function icon(device: DeviceInfo): IoniconName {
  const name = device.name.toLowerCase();
  if (name.includes('mac')) return 'laptop-outline';
  if (name.includes('ipad')) return 'tablet-portrait-outline';
  return iconForSymbol('iphone');
}

export default function HubDevicesScreen() {
  const { colors } = useTheme();
  const now = useNow(30000);
  const isFocused = useIsFocused();
  const model = useHubAdmin();
  const [removing, setRemoving] = useState<DeviceInfo | null>(null);
  const [isRefreshing, setRefreshing] = useState(false);

  const { loadDevices } = model;
  useEffect(() => {
    void loadDevices();
  }, [loadDevices]);

  const subtitle = (device: DeviceInfo, isThisPhone: boolean) => {
    const parts: string[] = [];
    if (isThisPhone) parts.push('This phone');
    else if (device.lastSeenMs !== null) parts.push(`Seen ${relative(new Date(device.lastSeenMs), now)}`);
    else parts.push('Not seen yet');
    if (isThisPhone) parts.push(`paired ${dayMonth(new Date(device.createdMs))}`);
    return parts.join(' · ');
  };

  const list = model.devices;
  const devices = list ? sorted(list) : [];

  return (
    <Screen
      title="Paired phones"
      refreshControl={
        <RefreshControl
          refreshing={isRefreshing}
          tintColor={colors.dim}
          onRefresh={() => {
            setRefreshing(true);
            void loadDevices().finally(() => setRefreshing(false));
          }}
        />
      }
    >
      {list ? (
        <>
          <Panel style={{ marginTop: 12 }}>
            {devices.map((device, index) => {
              const isThisPhone = device.id === list.you;
              return (
                <View key={device.id}>
                  {index > 0 && <Hairline />}
                  <View style={styles.row}>
                    <Ionicons name={icon(device)} size={19} color={colors.dim} style={styles.icon} />
                    <View style={styles.titles}>
                      <T>{device.name}</T>
                      <T variant="subheadline" tone="dim">
                        {subtitle(device, isThisPhone)}
                      </T>
                    </View>
                    {!isThisPhone ? <Action title="Remove" onPress={() => setRemoving(device)} /> : null}
                  </View>
                </View>
              );
            })}
          </Panel>
          <T variant="footnote" tone="dim" style={styles.footer}>
            A removed phone stops working with the hub at once. To use it again, pair it again. To remove this phone, use Leave this hub in
            Settings.
          </T>
        </>
      ) : (
        <ActivityIndicator color={colors.dim} style={{ marginTop: 80 }} />
      )}
      <Dialog
        visible={removing !== null}
        title={`Remove ${removing?.name ?? ''}?`}
        message={removing ? `${removing.name} can no longer reach the hub until it pairs again.` : null}
        onDismiss={() => setRemoving(null)}
        actions={
          removing
            ? [
                { title: 'Remove', destructive: true, onPress: () => void model.remove(removing) },
                { title: 'Cancel', cancel: true, onPress: () => {} },
              ]
            : []
        }
      />
      <Dialog
        visible={isFocused && model.errorMessage !== null}
        title="That didn't work"
        message={model.errorMessage}
        onDismiss={model.dismissError}
        actions={[{ title: 'OK', cancel: true, onPress: () => {} }]}
      />
    </Screen>
  );
}

// The same layout as Row, which only takes SF Symbol names.
const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.rowGap, minHeight: sizes.row },
  icon: { width: sizes.rowIcon, textAlign: 'center' },
  titles: { flex: 1, gap: spacing.rowLines, paddingVertical: 6 },
  footer: { paddingTop: 14, paddingHorizontal: 20 },
});
