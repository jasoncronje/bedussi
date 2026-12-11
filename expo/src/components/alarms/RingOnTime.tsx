/**
 * Android only: asks for exact alarms when they are off. Without them Android
 * may deliver an alarm's notification up to an hour late.
 */

import { useEffect, useState } from 'react';
import { AppState, View } from 'react-native';

import { Panel } from '../Glass';
import { Action } from '../Row';
import { T } from '../Text';
import { allowRingOnTime, canRingOnTime, isSupported, reschedule } from './notifications';

export function RingOnTime({ hasAlarms }: { hasAlarms: boolean }) {
  const [onTime, setOnTime] = useState(true);

  useEffect(() => {
    if (!isSupported) return;
    const check = () =>
      void canRingOnTime().then((ok) => {
        setOnTime((was) => {
          // Allowed in system settings without the button: schedule again on time.
          if (ok && !was) reschedule();
          return ok;
        });
      });
    check();
    const sub = AppState.addEventListener('change', (s) => {
      if (s === 'active') check();
    });
    return () => sub.remove();
  }, []);

  if (!isSupported || onTime || !hasAlarms) return null;
  return (
    <Panel style={{ marginBottom: 12 }}>
      <View style={{ paddingVertical: 12, gap: 12 }}>
        <View style={{ gap: 4 }}>
          <T variant="headline">Alarms may reach this phone late</T>
          <T variant="subheadline" tone="dim">
            The bed still wakes you on time. Android can hold the phone's alarm notification back by up to an hour unless Bedussi may set exact alarms.
          </T>
        </View>
        <View style={{ alignItems: 'flex-start' }}>
          <Action title="Allow exact alarms" onPress={() => void allowRingOnTime().then(setOnTime)} />
        </View>
      </View>
    </Panel>
  );
}
