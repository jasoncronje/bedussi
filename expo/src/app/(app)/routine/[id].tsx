import type { BedtimeRoutine, HubState, Profile } from '@bedussi/hub-client';
import { router, useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { TextInput, View } from 'react-native';

import { Dropdown, GlassKey, ToggleRow } from '@/components/Controls';
import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { Row, SectionLabel } from '@/components/Row';
import { SheetScreen } from '@/components/Sheet';
import { T, useBodyText } from '@/components/Text';
import { TimeWheel } from '@/components/TimeSheet';
import { WeekdayPicker } from '@/components/WeekdayPicker';
import { newRoutine, routineMoves, withRoutine } from '@/components/routines';
import { useSettings } from '@/components/settings';
import { useBed } from '@/components/useBed';
import { newID } from '@/components/uuid';
import { numeral, useTheme } from '@/design';
import { formatLevel, stepped, stopAfterText } from '@/design/format';

const dismiss = () => (router.canGoBack() ? router.back() : router.replace('/bedtime'));

export default function RoutineEditor() {
  const { id, enable } = useLocalSearchParams<{ id: string; enable?: string }>();
  const { profile, state } = useBed();
  if (!profile || !state) return null;
  return <RoutineForm key={id} id={id} enable={enable === '1'} initialProfile={profile} state={state} />;
}

function RoutineForm({ id, enable, initialProfile, state }: { id: string; enable: boolean; initialProfile: Profile; state: HubState }) {
  // A live update must never attach a newer revision to an open draft.
  const [profile] = useState(initialProfile);
  const routines = profile.routines ?? [];
  const [draft, setDraft] = useState(() => {
    if (id === 'new') return newRoutine(routines, newID());
    const existing = routines.find((routine) => routine.id === id);
    return existing && enable ? { ...existing, isEnabled: true } : existing;
  });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const { claim } = useBed();
  const { unit } = useSettings();
  const { colors } = useTheme();
  const bodyText = useBodyText();
  if (!draft) {
    return (
      <SheetScreen title="Bedtime" onCancel={dismiss}>
        <T tone="dim">This schedule is unavailable.</T>
      </SheetScreen>
    );
  }

  const edit = (change: Partial<BedtimeRoutine>) => setDraft((current) => current && { ...current, ...change });
  const save = async (updated: Profile) => {
    if (saving) return;
    setSaving(true);
    const failure = await claim(updated);
    setSaving(false);
    if (failure) setError(failure);
    else dismiss();
  };
  const usual = profile.night.bedtimeLevel;
  const level = draft.bedtimeLevel ?? usual;
  const step = (direction: number) => edit({ bedtimeLevel: stepped(unit, level, direction, state.limits) });
  const notice = draft.weekdays.length ? routineMoves(routines, draft) : 'Select at least one night.';
  const sounds = state.speaker.soundscapes;
  const audio = draft.audio;
  const preset = state.presets.find((p) => p.id.toLowerCase() === draft.basePresetID?.toLowerCase());

  return (
    <SheetScreen
      title={id === 'new' ? 'New schedule' : 'Bedtime'}
      onCancel={dismiss}
      confirm={{ title: 'Done', disabled: saving || !draft.weekdays.length, onPress: () => save(withRoutine(profile, draft)) }}
    >
      {error ? <T variant="subheadline" tone="warm">{error}</T> : null}
      <TimeWheel minutes={draft.bedtime.minutes} onChange={(minutes) => edit({ bedtime: { minutes } })} />
      <WeekdayPicker weekdays={draft.weekdays} onChange={(weekdays) => edit({ weekdays })} />
      {notice ? <T variant="subheadline" tone="dim" style={{ marginBottom: 16 }}>{notice}</T> : null}
      <Panel>
        <Row
          title="Name"
          showsLine={false}
          trailing={
            <TextInput
              value={draft.name ?? ''}
              onChangeText={(name) => edit({ name })}
              placeholder="Schedule name"
              accessibilityLabel="Schedule name"
              placeholderTextColor={colors.faint}
              returnKeyType="done"
              maxLength={64}
              style={[bodyText, { flex: 1, textAlign: 'right', paddingVertical: 8, marginLeft: 16, color: colors.ink }]}
            />
          }
        />
        {state.presets.length || draft.basePresetID ? (
          <Dropdown
            title="Base"
            selection={preset?.id ?? draft.basePresetID ?? ''}
            valueText={draft.basePresetID && !preset ? 'Unavailable' : undefined}
            options={[{ value: '', name: 'No change' }, ...state.presets.map((p) => ({ value: p.id, name: p.name }))]}
            onSelect={(value) => edit({ basePresetID: value || undefined })}
          />
        ) : null}
        {sounds.length || audio ? (
          <Dropdown
            title="Sound"
            selection={audio?.soundID ?? ''}
            valueText={audio && !sounds.some((s) => s.id === audio.soundID) ? 'Unavailable' : undefined}
            options={[{ value: '', name: 'Off' }, ...sounds.map((s) => ({ value: s.id, name: s.name }))]}
            onSelect={(soundID) => edit({ audio: soundID ? { soundID, minutes: audio?.minutes ?? 30 } : undefined })}
          />
        ) : null}
        {audio ? (
          <Dropdown
            title="Stop after"
            selection={audio.minutes}
            valueText={stopAfterText(audio.minutes)}
            options={[15, 30, 45, 60, 120, 0].map((value) => ({ value, name: stopAfterText(value) }))}
            onSelect={(minutes) => edit({ audio: { ...audio, minutes } })}
          />
        ) : null}
      </Panel>
      <SectionLabel>Bedtime temperature</SectionLabel>
      <Panel>
        <ToggleRow
          title={`Use usual temperature (${formatLevel(unit, usual)})`}
          showsLine={false}
          value={draft.bedtimeLevel == null}
          onChange={(on) => edit({ bedtimeLevel: on ? undefined : usual })}
        />
        {draft.bedtimeLevel != null ? (
          <Row
            title="Bedtime"
            trailing={
              <View style={{ flexDirection: 'row', alignItems: 'center' }}>
                <GlassKey symbol="minus" label="Bedtime cooler" size={44} onPress={() => step(-1)} />
                <T style={[numeral(28), { width: 64, textAlign: 'center' }]}>{formatLevel(unit, level)}</T>
                <GlassKey symbol="plus" label="Bedtime warmer" size={44} onPress={() => step(1)} />
              </View>
            }
          />
        ) : null}
      </Panel>
      {id !== 'new' ? (
        <Panel style={{ marginTop: 28 }}>
          <T color={colors.red} style={{ textAlign: 'center', paddingVertical: 16 }} onPress={() => setDeleting(true)} accessibilityRole="button">
            Delete schedule
          </T>
        </Panel>
      ) : null}
      <Dialog
        visible={deleting}
        title="Delete this schedule?"
        onDismiss={() => setDeleting(false)}
        actions={[
          { title: 'Delete', destructive: true, onPress: () => save({ ...profile, routines: routines.filter((r) => r.id !== id) }) },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
    </SheetScreen>
  );
}
