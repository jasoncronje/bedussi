/**
 * A profile is a name and where it sleeps; "new" makes a new one
 * (ProfileEditor.swift). Shown as a sheet.
 */

import type { Profile, RingingTaps, SideTaps, Zone } from '@bedussi/hub-client';
import { router, useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, TextInput, View } from 'react-native';

import { Segments, ToggleRow } from '@/components/Controls';
import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { Hairline, Row, SectionLabel } from '@/components/Row';
import { SideClaimCard } from '@/components/bed/SideClaimCard';
import { blockers as blockersOf, sharedZone } from '@/components/model';
import { useSettings } from '@/components/settings';
import { TapRow, gestures } from '@/components/settings/TapRow';
import { SheetScreen } from '@/components/Sheet';
import { T, useBodyText } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { newID } from '@/components/uuid';
import { useTheme } from '@/design';
import { namesList, zoneNames, zonePhrase } from '@/design/format';

const zones: Zone[] = ['left', 'right', 'both'];
/** The hub's defaults while an alarm rings: a double tap snoozes, a triple tap stops. */
const defaultRinging: RingingTaps = { double: { type: 'snoozeAlarm', minutes: 9 }, triple: { type: 'stopAlarm' }, quad: null };
const noTaps: SideTaps = { double: null, triple: null, quad: null, ringing: defaultRinging };
/** The hub's defaults. */
const defaultTaps: SideTaps = { double: { type: 'cooler', steps: 1 }, triple: { type: 'warmer', steps: 1 }, quad: null, ringing: defaultRinging };

function blankProfile(): Profile {
  return {
    id: newID(),
    name: '',
    zone: 'left',
    isPaused: false,
    isAway: false,
    night: {
      bedtime: { minutes: 22 * 60 },
      bedtimeLevel: 0,
      nightLevel: -20,
      dawnLevel: 0,
      leadMinutes: 30,
      nightAfterMinutes: 60,
      dawnAfterMinutes: 240,
      offAfterAlarmMinutes: 30,
      fallbackMinutes: 600,
    },
    alarms: [],
    base: { movesAtBedtime: false, flatAfterAlarm: false },
    audio: { playsAtBedtime: false, soundID: null, minutes: 30 },
    taps: { ...defaultTaps },
  };
}

export default function ProfileEditor() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { state, claim, send, isReadOnly } = useBed();
  const settings = useSettings();
  const { colors } = useTheme();
  const bodyText = useBodyText();
  const isNew = id === 'new';
  const original = state?.profiles.find((p) => p.id === id) ?? null;
  const [profile, setProfile] = useState<Profile>(() => original ?? blankProfile());
  const [pausing, setPausing] = useState<Profile[]>([]);
  const [isSaving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [isConfirmingDelete, setConfirmingDelete] = useState(false);

  if (!state) return null;
  const dismiss = () => (router.canGoBack() ? router.back() : router.replace('/'));
  const edit = (change: Partial<Profile>) => setProfile((p) => ({ ...p, ...change }));

  /** Active profiles this one would share a side with, while it is on. */
  const blockers = profile.isPaused ? [] : blockersOf(state, profile).filter((p) => p.id !== profile.id);
  const confirmed = blockers.length === pausing.length && blockers.every((owner) =>
    pausing.some((p) => p.id === owner.id && p.revision === owner.revision),
  );
  const isUnchanged = original?.zone === profile.zone && original?.isPaused === profile.isPaused;
  const isUnsettled = !isUnchanged && blockers.length > 0 && !confirmed;
  const hasChosenToPause = blockers.length > 0 && confirmed;
  const trimmed = profile.name.trim();
  const displayName = trimmed === '' ? 'this profile' : trimmed;
  /** Another profile already called this (trimmed, any case). A name kept
   *  unchanged from before the hub refused duplicates still saves. */
  const keepsOldName = original !== null && original.name.trim() === trimmed;
  const nameTakenBy = keepsOldName
    ? undefined
    : state.profiles.find(
        (p) => p.id.toLowerCase() !== profile.id.toLowerCase() && p.name.trim().toLowerCase() === trimmed.toLowerCase(),
      );

  const save = async () => {
    setSaving(true);
    setSaveError(null);
    const error = await claim(profile, hasChosenToPause ? pausing : []);
    setSaving(false);
    if (error) {
      setSaveError(error);
      return;
    }
    if (isNew) settings.setProfileID(profile.id);
    dismiss();
  };

  const claimCard = () => {
    if (blockers.length === 0) {
      return saveError ? (
        <T variant="subheadline" weight="medium" tone="warm" style={styles.note}>
          {saveError}
        </T>
      ) : null;
    }
    const names = namesList(blockers.map((p) => p.name));
    const place = zonePhrase(blockers.length === 1 ? sharedZone(profile, blockers[0]!) : 'both');
    return (
      <View style={{ paddingTop: 12 }}>
        {!hasChosenToPause ? (
          <SideClaimCard
            title={`${names} ${blockers.length === 1 ? 'has' : 'have'} ${place}`}
            message={`One profile runs on each side. Pause ${names} to make room; their settings stay as they are.`}
            error={saveError}
            primary={`Pause ${names}`}
            secondary={`Pause ${displayName} instead`}
            onPrimary={() => {
              setPausing(blockers);
              setSaveError(null);
            }}
            onSecondary={() => {
              edit({ isPaused: true });
              setSaveError(null);
            }}
          />
        ) : (
          <SideClaimCard
            title={`${names} ${blockers.length === 1 ? 'pauses' : 'pause'} when you save`}
            message={`${displayName} takes ${place}. Turn ${names} back on in Settings when you need to.`}
            error={saveError}
            primary={isSaving ? 'Saving' : 'Save'}
            secondary="Undo"
            isWorking={isSaving}
            onPrimary={save}
            onSecondary={() => {
              setPausing([]);
              setSaveError(null);
            }}
          />
        )}
      </View>
    );
  };

  return (
    <SheetScreen
      title={isNew ? 'New profile' : 'Profile'}
      onCancel={dismiss}
      confirm={{ title: 'Done', onPress: save, disabled: trimmed === '' || !!nameTakenBy || isUnsettled || isSaving }}
    >
      <Panel>
        <Row
          title="Name"
          showsLine={false}
          trailing={
            <TextInput
              value={profile.name}
              onChangeText={(name) => edit({ name })}
              placeholder="Name"
              placeholderTextColor={colors.faint}
              returnKeyType="done"
              style={[bodyText, styles.input, { color: colors.ink }]}
              accessibilityLabel="Name"
            />
          }
        />
      </Panel>
      {nameTakenBy ? (
        <T variant="subheadline" weight="medium" tone="warm" style={styles.note}>
          {`There's already a profile called ${nameTakenBy.name.trim()}. Pick another name.`}
        </T>
      ) : null}

      <SectionLabel>Sleeps on</SectionLabel>
      <Panel>
        <View style={{ paddingVertical: 4 }}>
          <Segments options={zones.map((z) => ({ value: z, name: zoneNames[z] }))} selection={profile.zone} onSelect={(zone) => edit({ zone })} />
        </View>
      </Panel>
      {claimCard()}

      {state.taps ? (
        <>
          <SectionLabel>Tap gestures</SectionLabel>
          <Panel>
            {gestures.map((gesture) => (
              <TapRow
                key={gesture}
                gesture={gesture}
                action={(profile.taps ?? noTaps)[gesture]}
                onChange={(action) => edit({ taps: { ...(profile.taps ?? noTaps), [gesture]: action } })}
                kinds="usual"
                showsLine={gesture !== 'double'}
              />
            ))}
          </Panel>
          {isReadOnly ? (
            <T variant="footnote" tone="dim" style={styles.note}>
              Eight Sleep handles taps while it runs the bed.
            </T>
          ) : null}
          <SectionLabel>While an alarm rings</SectionLabel>
          <Panel>
            {gestures.map((gesture) => {
              const taps = profile.taps ?? noTaps;
              const ringing = taps.ringing ?? defaultRinging;
              return (
                <TapRow
                  key={gesture}
                  gesture={gesture}
                  action={ringing[gesture]}
                  onChange={(action) => edit({ taps: { ...taps, ringing: { ...ringing, [gesture]: action } } })}
                  kinds="ringing"
                  showsLine={gesture !== 'double'}
                />
              );
            })}
          </Panel>
          <T variant="footnote" tone="dim" style={styles.note}>
            These replace the usual gestures until the alarm is over. A stop also turns the bed off for the night.
          </T>
        </>
      ) : null}

      <Panel style={{ marginTop: 24 }}>
        <ToggleRow
          title="Paused"
          subtitle={`The bed does nothing for ${displayName}`}
          showsLine={false}
          value={profile.isPaused}
          onChange={(isPaused) => edit({ isPaused })}
        />
        <ToggleRow
          title="Alarms ring on this phone"
          value={settings.ringProfileID === profile.id}
          onChange={(on) => settings.setRingProfileID(on ? profile.id : '')}
        />
        {!isNew && state.profiles.length > 1 ? (
          <View>
            <Hairline />
            <T color={colors.red} style={styles.destructive} onPress={() => setConfirmingDelete(true)} accessibilityRole="button">
              Delete profile
            </T>
          </View>
        ) : null}
      </Panel>

      <Dialog
        visible={isConfirmingDelete}
        title={`Delete ${profile.name}?`}
        message="Its alarms and temperatures go with it."
        onDismiss={() => setConfirmingDelete(false)}
        actions={[
          {
            title: 'Delete',
            destructive: true,
            onPress: () => {
              send({ type: 'deleteProfile', id: profile.id });
              if (settings.profileID === profile.id) settings.setProfileID('');
              dismiss();
            },
          },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
    </SheetScreen>
  );
}

const styles = StyleSheet.create({
  input: { flex: 1, textAlign: 'right', paddingVertical: 8, marginLeft: 16 },
  note: { paddingTop: 12, paddingHorizontal: 20 },
  destructive: { minHeight: 56, textAlignVertical: 'center', lineHeight: 56 },
});
