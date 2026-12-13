import type { BedtimeRoutine, Profile } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { useState } from 'react';
import { Pressable, View } from 'react-native';

import { Toggle } from '@/components/Controls';
import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { BarKey, Screen } from '@/components/Screen';
import { T } from '@/components/Text';
import { routineDays, routineMoves, routineTitle, withRoutine } from '@/components/routines';
import { useBed } from '@/components/useBed';
import { moods, numeral, useTheme } from '@/design';
import { timeText } from '@/design/format';

function edit(id: string, enable = false) {
  router.push({ pathname: '/routine/[id]', params: { id, enable: enable ? '1' : '0' } });
}

export default function BedtimeScreen() {
  const { profile, claim } = useBed();
  const { colors } = useTheme();
  const [confirmation, setConfirmation] = useState<{ profile: Profile; routine: BedtimeRoutine; message: string } | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (!profile) return null;
  const routines = profile.routines ?? [];

  async function save(original: Profile, routine: BedtimeRoutine) {
    setSaving(true);
    setError(await claim(withRoutine(original, routine)));
    setSaving(false);
  }

  const toggle = (routine: BedtimeRoutine, isEnabled: boolean) => {
    if (isEnabled && !routine.weekdays.length) return edit(routine.id, true);
    const changed = { ...routine, isEnabled };
    const message = routineMoves(routines, changed);
    if (message) setConfirmation({ profile, routine: changed, message });
    else void save(profile, changed);
  };

  return (
    <Screen
      title="Bedtime"
      mood={moods.cool}
      trailing={routines.length < 16 ? <BarKey symbol="add" label="Add schedule" onPress={() => edit('new')} /> : null}
    >
      {error ? <T variant="subheadline" tone="warm">{error}</T> : null}
      {!routines.length ? <T tone="dim" style={{ textAlign: 'center', paddingTop: 120 }}>No bedtime schedules</T> : null}
      {routines.map((routine) => {
        const enabled = routine.isEnabled !== false;
        return (
          <Panel key={routine.id} style={{ marginBottom: 12 }}>
            <View style={{ flexDirection: 'row', alignItems: 'center', gap: 12, paddingVertical: 12 }}>
              <Pressable
                style={{ flex: 1, gap: 4 }}
                onPress={() => edit(routine.id)}
                accessibilityRole="button"
                accessibilityHint="Edits this schedule"
              >
                <T style={[numeral(44), { color: enabled ? colors.ink : colors.faint }]} numberOfLines={1} adjustsFontSizeToFit>
                  {timeText(routine.bedtime.minutes)}
                </T>
                <T variant="subheadline" tone="dim">
                  {[routine.name, routineDays(routine)].filter(Boolean).join(' · ')}
                </T>
              </Pressable>
              <Toggle label={routineTitle(routine)} value={enabled} disabled={saving} onChange={(on) => toggle(routine, on)} />
            </View>
          </Panel>
        );
      })}
      {confirmation ? (
        <Dialog
          visible
          title={`Enable ${routineTitle(confirmation.routine)}?`}
          message={confirmation.message}
          onDismiss={() => setConfirmation(null)}
          actions={[
            { title: 'Enable', onPress: () => save(confirmation.profile, confirmation.routine) },
            { title: 'Cancel', cancel: true, onPress: () => {} },
          ]}
        />
      ) : null}
    </Screen>
  );
}
