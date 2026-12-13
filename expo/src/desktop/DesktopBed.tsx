/**
 * Bed in the desktop layout (mockup A, one profile at a time): the shown
 * profile's temperature as the hero with square minus and plus keys, its
 * status, then Tonight (the night's three phases, bedtime, the next alarm,
 * Cool fast and Nap), and Elevation, Last night and Audio with Away. The
 * profile switcher picks whose bed it is. Behaviour is the phone's
 * (useLevelControl, the same commands).
 */

import type { HubState, Profile } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { useState } from 'react';
import { Pressable, StyleSheet, View, useWindowDimensions } from 'react-native';

import { ProfileClaimSection } from '@/components/bed/SideClaimCard';
import { useLevelControl } from '@/components/bed/TemperatureSection';
import { GlassKey, Toggle } from '@/components/Controls';
import { Dialog } from '@/components/Dialog';
import * as Haptics from '@/components/haptics';
import { AlarmWarning } from '@/components/alarms/AlarmWarning';
import { currentPreset, isRunning, nextAlarm, nightPhases, phaseLevel, phaseNames, profileSide, soundName, target } from '@/components/model';
import { metricText } from '@/components/sleep/metrics';
import { useNights } from '@/components/sleep/useNights';
import { T } from '@/components/Text';
import { TimeSheet } from '@/components/TimeSheet';
import { useSettings } from '@/components/settings';
import { useBed } from '@/components/useBed';
import { useNow } from '@/components/useNow';
import { moodForTemperature, moods, numeral, useTheme } from '@/design';
import { clockText, countdown, formatLevel, timeText, timerMinutes, type TemperatureUnit } from '@/design/format';
import { hoursText, nightOf } from '@/web/loggerApi';

import { DesktopPage, pageFrame, pageGutter } from './DesktopPage';
import { ProfileSwitcher } from './ProfileSwitcher';
import { Act, DPanel, DRow, dtext, tabular, useDesk } from './ui';

/** Below this content width the three cards don't fit in one row: Elevation takes its own. */
const threeAcross = 900;

/**
 * Room for the hero's number, so the keys stay put while it changes (9 to
 * 10, on to off). Tabular digits at 132 pt are about 80 wide.
 */
const numberWidth = (unit: TemperatureUnit) => (unit === 'celsius' ? 340 : unit === 'fahrenheit' ? 280 : 232);

const dateLine = (now: Date) =>
  `${now.toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' })} · ${clockText(now)}`;

export function DesktopBed() {
  const { state, profile } = useBed();
  const now = useNow();
  const { width } = useWindowDimensions();
  const [pending, setPending] = useState<number | null>(null);
  if (!state || !profile) return null;
  const side = state[profileSide(profile.zone)];
  const mood = side.isOn ? moodForTemperature(pending ?? side.targetLevel ?? 0, state.limits) : moods.off;
  // The content column's width: the window less the sidebar and the page's gutters (Shell, DesktopPage).
  const wide = Math.min(width - 224 - pageGutter * 2, pageFrame) >= threeAcross;
  const elevation = state.presets.length > 0 ? <Elevation state={state} /> : null;
  return (
    <DesktopPage title="Bed" crumb={null} meta={dateLine(now)} mood={mood} groundHeight={640} groundSpread="58% 78%">
      <ProfileSwitcher />
      <Hero key={profile.id} state={state} profile={profile} now={now} pending={pending} setPending={setPending} />
      {wide ? (
        <View style={styles.row}>
          {elevation}
          <LastNight profile={profile} />
          <Audio state={state} profile={profile} />
        </View>
      ) : (
        <>
          {elevation ? <View style={styles.row}>{elevation}</View> : null}
          <View style={styles.row}>
            <LastNight profile={profile} />
            <Audio state={state} profile={profile} />
          </View>
        </>
      )}
    </DesktopPage>
  );
}

function Hero({
  state,
  profile,
  now,
  pending,
  setPending,
}: {
  state: HubState;
  profile: Profile;
  now: Date;
  pending: number | null;
  setPending: (level: number | null) => void;
}) {
  const { colors } = useTheme();
  const desk = useDesk();
  const side = state[profileSide(profile.zone)];
  const coolFastUntil = state.coolFastUntilMs[profileSide(profile.zone) === 'left' ? 0 : 1];
  const control = useLevelControl({ profile, side, coolFastUntil, limits: state.limits, now, pending, setPending });
  const { unit, isOn, shown, activePhase, canControl, step, setPower, status } = control;
  const [confirmingOff, setConfirmingOff] = useState(false);

  return (
    <View>
      <View style={styles.dial}>
        <View style={styles.key}>
          <GlassKey symbol="minus" label="Cooler" size={56} onPress={() => step(-1)} disabled={!canControl} />
        </View>
        <Pressable
          style={[styles.number, { width: numberWidth(unit) }]}
          disabled={!canControl}
          onPress={() => (isOn ? setConfirmingOff(true) : setPower(true))}
          accessibilityRole="button"
          accessibilityLabel={isOn ? `Temperature ${formatLevel(unit, shown)}` : 'Temperature off'}
          accessibilityHint={isOn ? 'Turns the bed off' : 'Turns the bed on'}
        >
          {/* Off is the desk's solid off grey: a see-through colour drew a
              darker stroke where Inter's two f's overlap. */}
          <T
            style={[numeral(isOn ? 132 : 80, 'semibold'), { lineHeight: 140, letterSpacing: isOn ? -4 : -1.5 }]}
            color={isOn ? colors.ink : desk.off}
            numberOfLines={1}
          >
            {isOn ? formatLevel(unit, shown) : 'Off'}
          </T>
          <T style={[dtext(14, 'medium', 20), styles.status]} tone="dim" numberOfLines={1}>
            {status}
          </T>
        </Pressable>
        <View style={styles.key}>
          <GlassKey symbol="plus" label="Warmer" size={56} onPress={() => step(1)} disabled={!canControl} />
        </View>
      </View>
      <ProfileClaimSection state={state} profile={profile} />
      <Tonight profile={profile} now={now} activePhase={activePhase} shownLevel={isOn ? shown : null} coolFastUntil={coolFastUntil} />
      <Dialog
        visible={confirmingOff}
        title="Turn the bed off?"
        onDismiss={() => setConfirmingOff(false)}
        actions={[
          { title: 'Turn off', destructive: true, onPress: () => setPower(false) },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
    </View>
  );
}

function Tonight({
  profile,
  now,
  activePhase,
  shownLevel,
  coolFastUntil,
}: {
  profile: Profile;
  now: Date;
  activePhase: string | null;
  shownLevel: number | null;
  coolFastUntil: number | null;
}) {
  const { colors } = useTheme();
  const desk = useDesk();
  const { send, save, canControl, state } = useBed();
  const { unit } = useSettings();
  const [pickingBedtime, setPickingBedtime] = useState(false);
  const running = isRunning(profile) && canControl;
  const next = nextAlarm(profile, now);

  return (
    <DPanel title="Tonight" href="/temperature" style={{ marginTop: 28 }}>
      <Pressable onPress={() => router.push('/temperature')} style={styles.phases} accessibilityHint="Opens temperature settings">
        {nightPhases.map((phase) => {
          const on = phase === activePhase;
          const level = on && shownLevel !== null ? shownLevel : phaseLevel(profile.night, phase);
          return (
            <View key={phase} style={styles.phase}>
              <T style={[dtext(24, 'medium', 28), tabular]} color={on ? colors.ink : desk.off}>
                {formatLevel(unit, level)}
              </T>
              <View style={[styles.phaseBar, { backgroundColor: on ? colors.ink : colors.line }]} />
              <T style={dtext(13, 'regular', 18)} color={on ? colors.ink : desk.off}>
                {phaseNames[phase]}
              </T>
            </View>
          );
        })}
      </Pressable>
      <View style={[styles.foot, { borderTopColor: colors.line }]}>
        <Pressable onPress={() => setPickingBedtime(true)} accessibilityRole="button" accessibilityLabel={`Bedtime ${timeText(profile.night.bedtime.minutes)}`}>
          <T style={dtext(14)} tone="dim">
            Bedtime{' '}
            <T style={[dtext(14, 'semibold'), tabular]} tone="ink">
              {timeText(profile.night.bedtime.minutes)}
            </T>
          </T>
        </Pressable>
        <Pressable onPress={() => router.push('/alarms')} accessibilityRole="link" style={{ flex: 1 }}>
          <T style={dtext(14)} tone="dim">
            Alarm{' '}
            <T style={[dtext(14, 'semibold'), tabular]} tone={next ? 'ink' : 'dim'}>
              {next ? clockText(next.date) : 'off'}
            </T>
          </T>
        </Pressable>
        {coolFastUntil ? (
          <Act
            title={`Cool fast · ${countdown(coolFastUntil, now)}`}
            onPress={() => {
              const t = target(profile, now);
              send({ type: 'setLevel', zone: profile.zone, level: t?.level ?? 0 });
              if (!t) send({ type: 'setPower', zone: profile.zone, isOn: false });
            }}
          />
        ) : (
          <Act
            title="Cool fast"
            disabled={!running}
            onPress={() => {
              Haptics.success();
              send({ type: 'coolFast', zone: profile.zone, minutes: 30 });
            }}
          />
        )}
        {profile.napEndsAt ? (
          <Act title={`Nap · ${countdown(profile.napEndsAt, now)}`} onPress={() => send({ type: 'cancelNap', profileId: profile.id })} />
        ) : (
          <Act
            title="Nap"
            disabled={!running}
            onPress={() => {
              Haptics.success();
              send({ type: 'startNap', profileId: profile.id, minutes: 20 });
            }}
          />
        )}
      </View>
      {next && state ? <AlarmWarning alarm={next.alarm} state={state} profile={profile} /> : null}
      <TimeSheet
        visible={pickingBedtime}
        title="Bedtime"
        minutes={profile.night.bedtime.minutes}
        onCancel={() => setPickingBedtime(false)}
        onDone={(minutes) => {
          setPickingBedtime(false);
          save(profile, (p) => ({ ...p, night: { ...p.night, bedtime: { minutes } } }));
        }}
      />
    </DPanel>
  );
}

function Elevation({ state }: { state: HubState }) {
  const desk = useDesk();
  const { colors } = desk;
  const { send, canControl } = useBed();
  const current = currentPreset(state);
  return (
    <DPanel title="Elevation" href="/elevation" style={{ flex: 1.15 }}>
      <View style={styles.presets}>
        {state.presets.slice(0, 4).map((p) => {
          const on = p.id === current?.id;
          return (
            <Pressable
              key={p.id}
              disabled={!canControl}
              onPress={() => {
                Haptics.lightImpact();
                send({ type: 'moveBase', head: p.head, feet: p.feet });
              }}
              accessibilityRole="button"
              accessibilityLabel={p.name}
              accessibilityState={{ selected: on }}
              style={({ hovered }: { hovered?: boolean }) => [styles.preset, { backgroundColor: on ? colors.ink : hovered ? desk.hover : desk.key }]}
            >
              <T style={dtext(13, 'semibold', 17)} color={on ? colors.background : colors.ink} numberOfLines={1}>
                {p.name}
              </T>
              <T style={[dtext(11, 'medium', 15), tabular, { opacity: on ? 0.6 : 1 }]} color={on ? colors.background : colors.dim}>
                {p.head}° · {p.feet}°
              </T>
            </Pressable>
          );
        })}
      </View>
    </DPanel>
  );
}

function LastNight({ profile }: { profile: Profile }) {
  const { nights, loading } = useNights(profile.zone);
  const night = nights[nights.length - 1] ?? null;
  const s = night?.summary;
  const vitals = [s?.br ? `Breath ${metricText('breathingRate', s.br.avg)}` : null, s?.hrv ? `HRV ${metricText('hrv', s.hrv.avg)}` : null].filter(Boolean).join(' · ');
  return (
    <DPanel title="Last night" href={night ? { pathname: '/nights/[day]', params: { day: nightOf(night.inMs) } } : '/nights'} style={{ flex: 1 }}>
      {night ? (
        <>
          <DRow
            first
            title="In bed"
            subtitle={`${clockText(new Date(night.inMs))} to ${clockText(new Date(night.outMs))}${night.exits ? ` · ${night.exits} ${night.exits === 1 ? 'exit' : 'exits'}` : ''}`}
            trailing={<T style={[dtext(14, 'semibold'), tabular]}>{hoursText(night.inBedMs || night.outMs - night.inMs)}</T>}
          />
          <DRow
            title="Heart rate"
            subtitle={vitals || null}
            trailing={<T style={[dtext(14, 'semibold'), tabular]}>{s?.hr ? metricText('heartRate', s.hr.avg) : '–'}</T>}
          />
        </>
      ) : (
        <DRow first title={loading ? 'Loading…' : 'No nights yet'} titleStyle={{ opacity: 0.6 }} />
      )}
    </DPanel>
  );
}

function Audio({ state, profile }: { state: HubState; profile: Profile }) {
  const { send, save } = useBed();
  const speaker = state.speaker;
  const hasSounds = speaker.soundscapes.length > 0;
  const shownID = speaker.playingId ?? profile.audio?.soundID ?? speaker.soundscapes[0]?.id ?? null;
  const isPlaying = speaker.playingId !== null;
  const name = soundName(state, shownID);
  const status = isPlaying ? (speaker.stopsAtMs ? `Stops at ${clockText(new Date(speaker.stopsAtMs))}` : 'Playing') : 'Off';
  return (
    <DPanel title="Audio" href="/audio" style={{ flex: 1 }}>
      {hasSounds && shownID ? (
        <DRow
          first
          title={name ?? 'Sound'}
          subtitle={status}
          trailing={
            <Act
              title={isPlaying ? 'Stop' : 'Play'}
              onPress={() => send(isPlaying ? { type: 'stopSound' } : { type: 'playSound', id: shownID, minutes: timerMinutes(profile.audio?.minutes ?? 30) })}
            />
          }
        />
      ) : null}
      <DRow
        first={!hasSounds}
        title="Away"
        subtitle="Pauses everything"
        trailing={<Toggle label="Away" value={profile.isAway} onChange={(isAway) => save(profile, (p) => ({ ...p, isAway }))} />}
      />
    </DPanel>
  );
}

const styles = StyleSheet.create({
  // The keys sit on the number's line (not on the hint's), close enough to read as one control.
  dial: { flexDirection: 'row', alignItems: 'flex-start', justifyContent: 'center', gap: 16, paddingTop: 20 },
  number: { alignItems: 'center' },
  // Centred on the number's 140 pt line.
  key: { marginTop: (140 - 56) / 2 },
  status: { textAlign: 'center', marginTop: -4 },
  phases: { flexDirection: 'row', gap: 12, paddingTop: 14, paddingBottom: 16 },
  phase: { flex: 1, alignItems: 'center', gap: 8 },
  phaseBar: { height: 3, alignSelf: 'stretch' },
  foot: { flexDirection: 'row', alignItems: 'center', gap: 16, paddingTop: 12, paddingBottom: 4, borderTopWidth: StyleSheet.hairlineWidth },
  // Cards in a row stretch to the tallest; the row spans Tonight's edges.
  row: { flexDirection: 'row', gap: 20, marginTop: 20, alignItems: 'stretch' },
  presets: { flexDirection: 'row', gap: 8, paddingTop: 12, paddingBottom: 10 },
  preset: { flex: 1, height: 58, borderRadius: 12, alignItems: 'center', justifyContent: 'center', paddingHorizontal: 6 },
});
