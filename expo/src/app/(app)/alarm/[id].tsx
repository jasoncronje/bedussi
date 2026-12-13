/**
 * Everything one alarm does (AlarmEditor.swift), with its Sound, Vibration
 * and Thermal alarm pages (AlarmSettingsPages.swift). Shown as a sheet; the
 * pages open inside it, as they do in the sheet's NavigationStack on iOS.
 */

import type { Alarm, HubState, Profile, SoundInfo, VibrationPattern, Zone } from '@bedussi/hub-client';
import Ionicons from '@expo/vector-icons/Ionicons';
import { router, useLocalSearchParams } from 'expo-router';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { AppState, BackHandler, Pressable, StyleSheet, View } from 'react-native';

import { CustomTonesPanel, ToneOptionsPage } from '@/components/alarms/CustomTones';
import { CommitSlider, Dropdown, GlassKey, ToggleRow } from '@/components/Controls';
import { Dialog } from '@/components/Dialog';
import { Glass, Panel } from '@/components/Glass';
import * as Haptics from '@/components/haptics';
import { KeyPress } from '@/components/Press';
import { LinkRow, Row, SectionLabel } from '@/components/Row';
import { SheetScreen } from '@/components/Sheet';
import { T } from '@/components/Text';
import { TimeWheel } from '@/components/TimeSheet';
import { soundName } from '@/components/model';
import { useBed } from '@/components/useBed';
import { useSettings } from '@/components/settings';
import { newID } from '@/components/uuid';
import { Act } from '@/desktop/ui';
import { useDesktopScale } from '@/desktop/useDesktop';
import { numeral, useTheme } from '@/design';
import { formatLevel, orderedWeekdays, stepped, weekdayName, type TemperatureUnit } from '@/design/format';

type Page = 'alarm' | 'sound' | 'vibration' | 'thermal' | 'tone';

const patternNames: Record<VibrationPattern, string> = { rise: 'Gradual', double: 'Heavy' };
const strengths = [
  { value: 25, name: 'Low' },
  { value: 50, name: 'Medium' },
  { value: 100, name: 'High' },
];
/** Vibration strength as three steps over the hub's 1-100. */
const strengthOf = (intensity: number) => (intensity < 38 ? 25 : intensity < 75 ? 50 : 100);

/** The alarm's volume, or the speaker's (rounded to the slider's steps) until it has its own. */
const volumeOf = (alarm: Alarm, speaker: number) => alarm.soundVolume ?? Math.min(100, Math.max(10, Math.round(speaker / 10) * 10));

/** Built-in tones and Chimes (HubSnapshot.alarmSounds). */
const alarmSounds = (state: HubState): SoundInfo[] => [
  ...state.speaker.alarmTones.filter((t) => !t.custom),
  ...state.speaker.soundscapes.filter((s) => s.id === 'chimes'),
];

const capitalized = (id: string) => id.charAt(0).toUpperCase() + id.slice(1);

export default function AlarmEditor() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { state, profile } = useBed();
  if (!state || !profile) return null;
  return <AlarmForm key={id} id={id} state={state} initialProfile={profile} />;
}

function AlarmForm({ id, state, initialProfile }: { id: string; state: HubState; initialProfile: Profile }) {
  // A live update must not give an old alarm draft a newer revision.
  const [profile] = useState(initialProfile);
  const { claim } = useBed();
  const [isSaving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const { unit } = useSettings();
  const { colors } = useTheme();
  const existing = profile.alarms.find((a) => a.id === id) ?? null;
  const [alarm, setAlarm] = useState<Alarm>(
    () =>
      existing ?? {
        id: newID(),
        time: { minutes: 7 * 60 },
        weekdays: [2, 3, 4, 5, 6],
        isEnabled: true,
        vibrates: true,
        vibrationIntensity: 50,
        vibrationPattern: 'rise',
        thermalWakeMinutes: 0,
        thermalWakeLevel: 30,
        soundID: alarmSounds(state)[0]?.id,
      },
  );
  const [page, setPage] = useState<Page>('alarm');
  const desk = useDesktopScale();
  /** The custom tone whose options are open. */
  const [toneOptions, setToneOptions] = useState<SoundInfo | null>(null);
  const [isConfirmingDelete, setConfirmingDelete] = useState(false);
  // Android's back button on Sound, Vibration or Thermal returns to the
  // alarm page, as the back key does, rather than closing the sheet.
  useEffect(() => {
    if (page === 'alarm') return;
    const sub = BackHandler.addEventListener('hardwareBackPress', () => {
      setPage(page === 'tone' ? 'sound' : 'alarm');
      return true;
    });
    return () => sub.remove();
  }, [page]);
  const isNew = existing === null;
  const edit = (change: Partial<Alarm>) => setAlarm((a) => ({ ...a, ...change }));
  const dismiss = () => (router.canGoBack() ? router.back() : router.replace('/alarms'));

  const saveAlarms = async (alarms: Alarm[]) => {
    setSaving(true);
    const error = await claim({ ...profile, alarms });
    setSaving(false);
    if (error) setSaveError(error);
    else dismiss();
  };
  const done = () => saveAlarms(isNew ? [...profile.alarms, alarm] : profile.alarms.map((a) => (a.id === alarm.id ? alarm : a)));

  const soundSummary = () => {
    if (!alarm.soundID) return 'None';
    const name = soundName(state, alarm.soundID) ?? capitalized(alarm.soundID);
    return `${name} · ${volumeOf(alarm, state.speaker.volume)}%`;
  };
  const vibrationSummary = () => {
    if (alarm.vibrates === false) return 'Off';
    const pattern = (alarm.vibrationPattern === 'double' ? 'double' : 'rise') as VibrationPattern;
    return `${patternNames[pattern]} · ${strengths.find((s) => s.value === strengthOf(alarm.vibrationIntensity ?? 50))!.name}`;
  };
  const thermalSummary = () => (alarm.thermalWakeMinutes > 0 ? `${formatLevel(unit, alarm.thermalWakeLevel)} · ${alarm.thermalWakeMinutes} min` : 'Off');

  if (page === 'tone' && toneOptions) {
    const tones = state.speaker.alarmTones.filter((t) => t.custom);
    return (
      <PageScreen title={tones.find((t) => t.id === toneOptions.id)?.name ?? toneOptions.name} onBack={() => setPage('sound')} backLabel="Sound" trailing={null}>
        <ToneOptionsPage
          key={toneOptions.id}
          tone={toneOptions}
          tones={tones}
          soundID={alarm.soundID}
          fallbackID={alarmSounds(state)[0]?.id}
          onSelect={(soundID) => edit({ soundID })}
          onDeleted={() => setPage('sound')}
        />
      </PageScreen>
    );
  }

  if (page !== 'alarm' && page !== 'tone') {
    const back = () => setPage('alarm');
    const titles = { sound: 'Sound', vibration: 'Vibration', thermal: 'Thermal alarm' } as const;
    // The sound alone or the vibration alone, as the iOS pages preview them.
    const preview: Alarm | null = page === 'sound' ? { ...alarm, vibrates: false } : page === 'vibration' ? { ...alarm, soundID: undefined } : null;
    return (
      <PageScreen title={titles[page]} onBack={back} trailing={preview ? <PreviewKey alarm={preview} zone={profile.zone} /> : null}>
        {page === 'sound' ? (
          <SoundPage
            state={state}
            alarm={alarm}
            edit={edit}
            openTone={(tone) => {
              setToneOptions(tone);
              setPage('tone');
            }}
          />
        ) : null}
        {page === 'vibration' ? <VibrationPage alarm={alarm} edit={edit} /> : null}
        {page === 'thermal' ? <ThermalPage state={state} unit={unit} alarm={alarm} edit={edit} /> : null}
      </PageScreen>
    );
  }

  return (
    <SheetScreen title={isNew ? 'New alarm' : 'Alarm'} onCancel={dismiss} confirm={{ title: 'Done', onPress: done, disabled: isSaving }}>
      {saveError ? <T variant="subheadline" tone="warm">{saveError}</T> : null}
      <TimeWheel minutes={alarm.time.minutes} onChange={(minutes) => edit({ time: { minutes } })} />

      <View style={[styles.weekdays, desk && styles.deskWeekdays]}>
        {orderedWeekdays.map((day) => {
          const isOn = alarm.weekdays.includes(day);
          return (
            <Pressable
              key={day}
              style={styles.weekday}
              onPress={() => {
                Haptics.selection();
                edit({ weekdays: isOn ? alarm.weekdays.filter((d) => d !== day) : [...alarm.weekdays, day].sort() });
              }}
              accessibilityRole="button"
              accessibilityLabel={weekdayName(day)}
              accessibilityState={{ selected: isOn }}
            >
              <T weight={isOn ? 'semibold' : 'regular'} tone={isOn ? 'ink' : 'faint'}>
                {weekdayName(day).charAt(0)}
              </T>
              <View style={[styles.dot, { backgroundColor: isOn ? colors.ink : 'transparent' }]} />
            </Pressable>
          );
        })}
      </View>

      <Panel>
        <LinkRow title="Sound" showsLine={false} value={soundSummary()} onPress={() => setPage('sound')} />
        <LinkRow title="Vibration" value={vibrationSummary()} onPress={() => setPage('vibration')} />
        <LinkRow title="Thermal alarm" value={thermalSummary()} onPress={() => setPage('thermal')} />
      </Panel>

      {!isNew ? (
        <Panel style={{ marginTop: 28 }}>
          <T color={colors.red} style={styles.destructive} onPress={() => setConfirmingDelete(true)} accessibilityRole="button">
            Delete alarm
          </T>
        </Panel>
      ) : null}

      <Dialog
        visible={isConfirmingDelete}
        title="Delete this alarm?"
        onDismiss={() => setConfirmingDelete(false)}
        actions={[
          {
            title: 'Delete',
            destructive: true,
            onPress: () => saveAlarms(profile.alarms.filter((a) => a.id !== alarm.id)),
          },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
    </SheetScreen>
  );
}

/** A page pushed inside the sheet: a back key, its title, and a key on the right. */
function PageScreen({
  title,
  onBack,
  backLabel = 'Alarm',
  trailing,
  children,
}: {
  title: string;
  onBack: () => void;
  backLabel?: string;
  trailing: ReactNode;
  children: ReactNode;
}) {
  return (
    <SheetScreen title={title} onCancel={onBack} back backLabel={backLabel} trailing={trailing}>
      {children}
    </SheetScreen>
  );
}

function SoundPage({
  state,
  alarm,
  edit,
  openTone,
}: {
  state: HubState;
  alarm: Alarm;
  edit: (change: Partial<Alarm>) => void;
  openTone: (tone: SoundInfo) => void;
}) {
  const { colors } = useTheme();
  const sounds = alarmSounds(state);
  const choices = [...sounds];
  // The alarm's own sound if it is another and not a custom tone.
  if (alarm.soundID && !choices.some((s) => s.id === alarm.soundID) && !alarm.soundID.startsWith('custom-')) {
    choices.push({ id: alarm.soundID, name: soundName(state, alarm.soundID) ?? capitalized(alarm.soundID), symbol: 'speaker.wave.2' });
  }
  const volume = volumeOf(alarm, state.speaker.volume);
  const [shown, setShown] = useState(volume);
  const [seenVolume, setSeenVolume] = useState(volume);
  if (seenVolume !== volume) {
    setSeenVolume(volume);
    setShown(volume);
  }

  const row = (id: string | undefined, title: string, showsLine: boolean) => (
    <Pressable
      key={id ?? 'none'}
      onPress={() => {
        if (alarm.soundID !== id) Haptics.selection();
        edit({ soundID: id });
      }}
      accessibilityRole="button"
      accessibilityState={{ selected: alarm.soundID === id }}
    >
      <Row title={title} showsLine={showsLine} trailing={alarm.soundID === id ? <Ionicons name="checkmark" size={20} color={colors.cool} /> : null} />
    </Pressable>
  );

  return (
    <>
      <Panel style={{ opacity: alarm.soundID ? 1 : 0.5 }}>
        <View pointerEvents={alarm.soundID ? 'auto' : 'none'}>
          <View style={styles.volumeHead}>
            <T>Volume</T>
            <T style={[numeral(20), { color: colors.dim }]}>{`${shown}%`}</T>
          </View>
          <View style={styles.slider}>
            <T variant="caption" tone="dim">
              Quiet
            </T>
            <View style={{ flex: 1 }}>
              <CommitSlider label="Volume" value={volume} min={10} max={100} step={10} onChange={setShown} onCommit={(soundVolume) => edit({ soundVolume })} />
            </View>
            <T variant="caption" tone="dim">
              Loud
            </T>
          </View>
        </View>
      </Panel>
      <Panel style={{ marginTop: 16 }}>
        {row(undefined, 'None', false)}
        {choices.map((sound) => row(sound.id, sound.name, true))}
        {sounds.length === 0 ? <Row title="No speaker" subtitle="Sounds show here when the Base speaker is connected." /> : null}
      </Panel>
      {sounds.length > 0 ? (
        <>
          <SectionLabel>Your tones</SectionLabel>
          <CustomTonesPanel
            tones={state.speaker.alarmTones.filter((t) => t.custom)}
            soundID={alarm.soundID}
            onSelect={(soundID) => edit({ soundID })}
            onOptions={openTone}
          />
        </>
      ) : null}
    </>
  );
}

function VibrationPage({ alarm, edit }: { alarm: Alarm; edit: (change: Partial<Alarm>) => void }) {
  const vibrates = alarm.vibrates !== false;
  return (
    <Panel>
      <ToggleRow title="Vibrate the bed" showsLine={false} value={vibrates} onChange={(on) => edit({ vibrates: on })} />
      {vibrates ? (
        <>
          <Dropdown
            title="Vibration pattern"
            selection={alarm.vibrationPattern === 'double' ? 'double' : 'rise'}
            options={(['rise', 'double'] as const).map((p) => ({ value: p, name: patternNames[p] }))}
            onSelect={(vibrationPattern) => edit({ vibrationPattern })}
          />
          <Dropdown
            title="Strength"
            selection={strengthOf(alarm.vibrationIntensity ?? 50)}
            options={strengths}
            onSelect={(vibrationIntensity) => edit({ vibrationIntensity })}
          />
        </>
      ) : null}
    </Panel>
  );
}

function ThermalPage({ state, unit, alarm, edit }: { state: HubState; unit: TemperatureUnit; alarm: Alarm; edit: (change: Partial<Alarm>) => void }) {
  const { colors } = useTheme();
  const isOn = alarm.thermalWakeMinutes > 0;
  const level = alarm.thermalWakeLevel;
  const starts = [...new Set([15, 20, 30, 45, 60, alarm.thermalWakeMinutes])].filter((m) => m > 0).sort((a, b) => a - b);
  return (
    <Panel>
      <ToggleRow title="Warm the bed first" showsLine={false} value={isOn} onChange={(on) => edit({ thermalWakeMinutes: on ? 30 : 0 })} />
      {isOn ? (
        <>
          <Row
            title="Warm to"
            minHeight={72}
            trailing={
              <View style={{ flexDirection: 'row', alignItems: 'center' }}>
                <GlassKey symbol="minus" label="Cooler" size={44} onPress={() => edit({ thermalWakeLevel: stepped(unit, level, -1, state.limits) })} />
                <T style={[numeral(28), { width: 64, textAlign: 'center', color: level < 0 ? colors.cool : level > 0 ? colors.warm : colors.dim }]}>
                  {formatLevel(unit, level)}
                </T>
                <GlassKey symbol="plus" label="Warmer" size={44} onPress={() => edit({ thermalWakeLevel: stepped(unit, level, 1, state.limits) })} />
              </View>
            }
          />
          <Dropdown
            title="Starts"
            selection={alarm.thermalWakeMinutes}
            options={starts.map((m) => ({ value: m, name: `${m} min before` }))}
            onSelect={(thermalWakeMinutes) => edit({ thermalWakeMinutes })}
          />
        </>
      ) : null}
    </Panel>
  );
}

/** HubCommand.previewSeconds: the hub rings a preview this long unless sent again. */
const previewSeconds = 180;

/**
 * Play and pause at the top right: rings the bed with `alarm` (saved or
 * not) until paused or the page goes away (AlarmPreview in AlarmSettingsPages.swift).
 */
function PreviewKey({ alarm, zone }: { alarm: Alarm; zone: Zone }) {
  const { hub, canControl } = useBed();
  const { colors } = useTheme();
  const desk = useDesktopScale();
  const [isPlaying, setPlaying] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const sent = useRef(false);
  const canPlay = (alarm.vibrates !== false || !!alarm.soundID) && canControl;
  const key = JSON.stringify(alarm);

  if (!canPlay && isPlaying) setPlaying(false);

  useEffect(() => {
    const sub = AppState.addEventListener('change', (s) => s !== 'active' && setPlaying(false));
    return () => sub.remove();
  }, []);

  useEffect(() => {
    const stop = () => {
      if (!sent.current) return;
      sent.current = false;
      hub.send({ type: 'stopAlarm', alarmId: 'preview' }).catch(() => {});
    };
    if (!isPlaying) {
      stop();
      return;
    }
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const play = async () => {
      if (cancelled) return;
      try {
        await hub.send({
          type: 'previewAlarm',
          zone,
          vibrates: alarm.vibrates !== false,
          vibrationIntensity: alarm.vibrationIntensity,
          vibrationPattern: alarm.vibrationPattern === 'double' ? 'double' : 'rise',
          soundID: alarm.soundID,
          soundVolume: alarm.soundVolume,
          seconds: previewSeconds,
        });
        sent.current = true;
        timer = setTimeout(play, (previewSeconds - 15) * 1000);
      } catch (e) {
        if (cancelled) return;
        setProblem(`Didn't play: ${e instanceof Error ? e.message : String(e)}`);
        setPlaying(false);
      }
    };
    // A slider drag sends once it settles.
    timer = setTimeout(play, sent.current ? 300 : 0);
    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isPlaying, key]);

  useEffect(
    () => () => {
      if (sent.current) hub.send({ type: 'stopAlarm', alarmId: 'preview' }).catch(() => {});
    },
    [hub],
  );

  const toggle = () => {
    setProblem(null);
    Haptics.lightImpact();
    setPlaying(!isPlaying);
  };
  return (
    <>
      {desk ? (
        // The desktop layout: an action word beside the page's title.
        <Act title={isPlaying ? 'Stop' : 'Play'} onPress={toggle} disabled={!canPlay && !isPlaying} />
      ) : (
        <KeyPress onPress={toggle} disabled={!canPlay && !isPlaying} radius={22} accessibilityRole="button" accessibilityLabel={isPlaying ? 'Pause' : 'Play'}>
          <Glass radius={22} style={styles.round}>
            <Ionicons name={isPlaying ? 'pause' : 'play'} size={20} color={colors.ink} />
          </Glass>
        </KeyPress>
      )}
      {problem ? (
        <View style={styles.problemWrap} pointerEvents="none">
          <Glass radius={22} style={styles.problem}>
            <T variant="subheadline" tone="warm">
              {problem}
            </T>
          </Glass>
        </View>
      ) : null}
    </>
  );
}

const styles = StyleSheet.create({
  weekdays: { flexDirection: 'row', paddingTop: 8, paddingBottom: 24 },
  deskWeekdays: { width: 420, alignSelf: 'center' },
  weekday: { flex: 1, minHeight: 44, alignItems: 'center', justifyContent: 'center', gap: 6 },
  dot: { width: 4, height: 4, borderRadius: 2 },
  destructive: { minHeight: 56, lineHeight: 56 },
  volumeHead: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', paddingTop: 16 },
  slider: { flexDirection: 'row', alignItems: 'center', gap: 12, paddingBottom: 12, paddingTop: 8 },
  round: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  problemWrap: { position: 'absolute', top: 56, right: 0, width: 300 },
  problem: { paddingHorizontal: 20, paddingVertical: 12 },
});
