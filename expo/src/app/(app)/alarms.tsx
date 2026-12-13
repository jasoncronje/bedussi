/** Every alarm of one profile. The switch turns one off without losing it (AlarmsView.swift). */

import type { Alarm } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { Pressable, StyleSheet, View } from 'react-native';

import { AlarmWarning } from '@/components/alarms/AlarmWarning';
import { RingOnTime } from '@/components/alarms/RingOnTime';
import { Toggle } from '@/components/Controls';
import { Panel } from '@/components/Glass';
import { BarKey, Screen } from '@/components/Screen';
import { T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { moods, numeral, useTheme } from '@/design';
import { daysText, timeText } from '@/design/format';

export default function AlarmsScreen() {
  const { state, profile, save, error } = useBed();
  const { colors } = useTheme();
  if (!state || !profile) return null;

  const detail = (alarm: Alarm) => (alarm.thermalWakeMinutes > 0 ? `${daysText(alarm)} · warms first` : daysText(alarm));
  const setEnabled = (alarm: Alarm, isEnabled: boolean) =>
    save(profile, (p) => ({ ...p, alarms: p.alarms.map((a) => (a.id === alarm.id ? { ...a, isEnabled } : a)) }));

  return (
    <Screen
      title="Alarms"
      mood={moods.warm}
      trailing={<BarKey symbol="add" label="Add alarm" onPress={() => router.push({ pathname: '/alarm/[id]', params: { id: 'new' } })} />}
    >
      <RingOnTime hasAlarms={profile.alarms.some((a) => a.isEnabled)} />
      {error ? <T variant="subheadline" tone="warm">{error}</T> : null}
      {profile.alarms.length === 0 ? (
        <T tone="dim" style={{ textAlign: 'center', paddingTop: 120 }}>
          No alarms
        </T>
      ) : null}
      {profile.alarms.map((alarm) => (
        <Panel key={alarm.id} style={{ marginBottom: 12 }}>
          <View style={styles.row}>
            <Pressable
              style={{ flex: 1, gap: 4 }}
              onPress={() => router.push({ pathname: '/alarm/[id]', params: { id: alarm.id } })}
              accessibilityRole="button"
              accessibilityHint="Edits this alarm"
            >
              <T style={[numeral(44), { color: alarm.isEnabled ? colors.ink : colors.faint }]} numberOfLines={1} adjustsFontSizeToFit>
                {timeText(alarm.time.minutes)}
              </T>
              <T variant="subheadline" tone="dim">
                {detail(alarm)}
              </T>
              <AlarmWarning alarm={alarm} state={state} profile={profile} />
            </Pressable>
            <Toggle value={alarm.isEnabled} onChange={(on) => setEnabled(alarm, on)} label={`Alarm at ${timeText(alarm.time.minutes)}`} />
          </View>
        </Panel>
      ))}
    </Screen>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: 12, paddingVertical: 12 },
});
