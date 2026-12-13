/** The alarm that rings next, with its switch; or the snoozed one, with Stop (AlarmSection.swift). */

import { alarmBelongsTo, type HubState, type Profile } from '@bedussi/hub-client';
import { StyleSheet, View } from 'react-native';

import { AlarmWarning } from '@/components/alarms/AlarmWarning';
import { numeral, useTheme } from '@/design';
import { clockText, countdown, daysText, timeText } from '@/design/format';

import { Toggle } from '../Controls';
import { Glass, Panel } from '../Glass';
import { KeyPress } from '../Press';
import { nextAlarm } from '../model';
import { Hairline, SectionHeader } from '../Row';
import { T } from '../Text';
import { useBed } from '../useBed';

export function AlarmSection({ state, profile, now }: { state: HubState; profile: Profile; now: Date }) {
  const { colors } = useTheme();
  const { send, save, error } = useBed();
  const snoozed = state.alarms.find((a) => a.snoozedUntilMs !== null && alarmBelongsTo(a, profile));
  const next = nextAlarm(profile, now, state.timeZone);
  const shown = next?.alarm ?? profile.alarms[0] ?? null;

  const subtitle = !shown ? 'Add one' : !next ? `${daysText(shown)} · off` : `${daysText(shown)} · ${countdown(next.date, now)}`;

  return (
    <Panel>
      <SectionHeader title="Alarm" href="/alarms" />
      <Hairline style={{ marginBottom: 16 }} />
      {error ? <T variant="subheadline" tone="warm">{error}</T> : null}
      {snoozed?.snoozedUntilMs ? (
        <View style={styles.row}>
          <View style={styles.text}>
            <T style={[numeral(44), { color: colors.warm }]} numberOfLines={1} adjustsFontSizeToFit>
              {clockText(new Date(snoozed.snoozedUntilMs))}
            </T>
            <T variant="subheadline" tone="dim">
              Snoozed · rings again {countdown(snoozed.snoozedUntilMs, now)}
            </T>
          </View>
          <KeyPress onPress={() => send({ type: 'stopAlarm', alarmId: snoozed.id })} radius={22} accessibilityRole="button" accessibilityLabel="Stop">
            <Glass radius={22} style={styles.stop}>
              <T weight="medium">Stop</T>
            </Glass>
          </KeyPress>
        </View>
      ) : (
        <View style={styles.row}>
          <View style={styles.text}>
            <T style={[numeral(44), { color: next ? colors.ink : colors.faint }]} numberOfLines={1} adjustsFontSizeToFit>
              {shown ? timeText(shown.time.minutes) : 'None'}
            </T>
            <T variant="subheadline" tone="dim">
              {subtitle}
            </T>
            {shown ? <AlarmWarning alarm={shown} state={state} profile={profile} /> : null}
          </View>
          {shown ? (
            <Toggle
              label={`Alarm at ${timeText(shown.time.minutes)}`}
              value={shown.isEnabled}
              onChange={(on) =>
                save(profile, (p) => ({ ...p, alarms: p.alarms.map((a) => (a.id === shown.id ? { ...a, isEnabled: on } : a)) }))
              }
            />
          ) : null}
        </View>
      )}
    </Panel>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', paddingBottom: 12, gap: 12 },
  text: { flex: 1, gap: 6 },
  stop: { height: 44, paddingHorizontal: 18, alignItems: 'center', justifyContent: 'center' },
});
