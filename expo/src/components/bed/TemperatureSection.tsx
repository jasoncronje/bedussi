/**
 * Minus, the number, plus; what the bed is doing; and the three phases of
 * the night (TemperatureSection.swift). During a night, minus and plus change
 * the running phase, so the big number and that phase always agree.
 */

import type { Limits, Profile, SideState } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { useEffect, useRef, useState } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';

import { numeral, useTheme } from '@/design';
import { clockText, formatLevel, stepped } from '@/design/format';

import { GlassKey } from '../Controls';
import { Dialog } from '../Dialog';
import { Panel } from '../Glass';
import * as Haptics from '../haptics';
import { activeNightPhase, isRunning, nightPhases, phaseLevel, phaseNames, powerCommands, startLevel, withPhaseLevel } from '../model';
import { Hairline, SectionHeader } from '../Row';
import { useSettings } from '../settings';
import { T } from '../Text';
import { useBed } from '../useBed';

export interface LevelControlProps {
  profile: Profile;
  side: SideState;
  coolFastUntil: number | null;
  limits: Limits;
  now: Date;
  pending: number | null;
  setPending: (level: number | null) => void;
}

/**
 * The temperature's behaviour without its look, shared by this section and
 * the web's desktop Bed page: the level shown, minus and plus (taps gathered
 * and sent after a pause), power, and the status line.
 */
export function useLevelControl({ profile, side, coolFastUntil, limits, now, pending, setPending }: LevelControlProps) {
  const { unit } = useSettings();
  const { state, send, save, canControl: hubCanControl, isOffline, isReadOnly } = useBed();
  const isOn = side.isOn ?? false;
  const targetLevel = side.targetLevel ?? 0;
  const currentLevel = side.currentLevel ?? targetLevel;
  const shown = pending ?? targetLevel;
  const activePhase = activeNightPhase(profile, now, state?.profileStages);
  const canControl = isRunning(profile) && hubCanControl;

  // The level tapped to but not yet sent, so fast taps are not lost; sent
  // after a pause, and dropped if the hub never reports it.
  const latest = useRef({ profile, activePhase });
  useEffect(() => {
    latest.current = { profile, activePhase };
  });
  useEffect(() => {
    if (pending === null) return;
    const commit = setTimeout(() => {
      const { profile: p, activePhase: phase } = latest.current;
      if (phase) save(p, (copy) => ({ ...copy, night: withPhaseLevel(copy.night, phase, pending) }));
      send({ type: 'setLevel', zone: p.zone, level: pending });
    }, 300);
    const giveUp = setTimeout(() => setPending(null), 5300);
    return () => {
      clearTimeout(commit);
      clearTimeout(giveUp);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pending]);

  // Only the hub confirming the latest tap ends the wait.
  useEffect(() => {
    if (pending !== null && side.targetLevel === pending) setPending(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [side.targetLevel]);

  const setPower = (on: boolean) => {
    Haptics.mediumImpact();
    for (const command of powerCommands(profile, activePhase, on)) send(command);
  };

  const step = (direction: number) => {
    // The first tap from off only turns the side on, at the night's level.
    if (!isOn) return setPower(true);
    const next = stepped(unit, shown, direction, limits);
    if (next === shown) {
      Haptics.rigidImpact();
    } else {
      Haptics.selection();
      setPending(next);
    }
  };

  let status: string;
  if (isOffline) status = 'Hub offline';
  else if (isReadOnly) status = isOn ? `Read-only · bed at ${formatLevel(unit, currentLevel)}` : 'Read-only · off';
  else if (profile.isPaused) status = 'Paused';
  else if (profile.isAway) status = 'Away';
  else if (!isOn) status = 'Tap to turn on';
  else if (coolFastUntil) status = `Cool fast · until ${clockText(new Date(coolFastUntil))}`;
  else if (currentLevel === targetLevel) status = `Bed at ${formatLevel(unit, currentLevel)}`;
  else status = `${currentLevel > targetLevel ? 'Cooling' : 'Warming'} · bed at ${formatLevel(unit, currentLevel)}`;

  return { unit, isOn, shown, activePhase, canControl, step, setPower, status };
}

export function TemperatureSection(props: LevelControlProps) {
  const { profile } = props;
  const bedtimeLevel = startLevel(profile, props.now);
  const { colors } = useTheme();
  const [confirmingOff, setConfirmingOff] = useState(false);
  const { unit, isOn, shown, activePhase, canControl, step, setPower, status } = useLevelControl(props);

  return (
    <View>
      <View style={styles.keys}>
        <GlassKey symbol="minus" label="Cooler" size={68} onPress={() => step(-1)} disabled={!canControl} />
        <Pressable
          style={styles.number}
          disabled={!canControl}
          onPress={() => (isOn ? setConfirmingOff(true) : setPower(true))}
          accessibilityRole="button"
          accessibilityLabel={isOn ? `Temperature ${formatLevel(unit, shown)}` : 'Temperature off'}
          accessibilityHint={isOn ? 'Turns the bed off' : 'Turns the bed on'}
        >
          {/* Tracking -3 overlaps the two f's of "Off"; a translucent colour
              (or a text view's own alpha) paints the overlap twice. Draw
              opaque and fade the composited layer instead. */}
          <View style={{ opacity: isOn ? 1 : alpha(colors.dim) }} needsOffscreenAlphaCompositing={!isOn}>
            <T
              style={[numeral(isOn ? 112 : 72, 'semibold'), { letterSpacing: -3, color: isOn ? colors.ink : opaque(colors.dim) }]}
              numberOfLines={1}
              adjustsFontSizeToFit
              minimumFontScale={0.5}
            >
              {isOn ? formatLevel(unit, shown) : 'Off'}
            </T>
          </View>
        </Pressable>
        <GlassKey symbol="plus" label="Warmer" size={68} onPress={() => step(1)} disabled={!canControl} />
      </View>

      <T variant="callout" weight="medium" tone="dim" style={styles.status}>
        {status}
      </T>

      <Panel style={{ marginTop: 24 }}>
        <SectionHeader title="Tonight" href="/temperature" />
        <Hairline />
        <Pressable onPress={() => router.push('/temperature')} style={styles.phases} accessibilityHint="Opens temperature settings">
          {nightPhases.map((phase) => {
            const on = phase === activePhase;
            const scheduled = phase === 'bedtime' ? bedtimeLevel : phaseLevel(profile.night, phase);
            const level = on && isOn ? shown : scheduled;
            return (
              <View key={phase} style={styles.phase}>
                <T style={[numeral(26), { color: on ? colors.ink : colors.dim }]}>{formatLevel(unit, level)}</T>
                <View style={[styles.phaseBar, { backgroundColor: on ? colors.ink : colors.line }]} />
                <T variant="subheadline" tone={on ? 'ink' : 'dim'}>
                  {phaseNames[phase]}
                </T>
              </View>
            );
          })}
        </Pressable>
      </Panel>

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

const styles = StyleSheet.create({
  keys: { flexDirection: 'row', alignItems: 'center', paddingHorizontal: 4 },
  number: { flex: 1, height: 124, alignItems: 'center', justifyContent: 'center' },
  status: { textAlign: 'center' },
  phases: { flexDirection: 'row', gap: 12, paddingVertical: 16 },
  phase: { flex: 1, alignItems: 'center', gap: 8 },
  phaseBar: { height: 3, alignSelf: 'stretch' },
});

/** `rgba(r, g, b, a)` without its alpha, and the alpha alone. */
function opaque(color: string): string {
  return color.replace(/^rgba\(([^,]+),([^,]+),([^,]+),[^)]+\)$/, 'rgb($1,$2,$3)');
}
function alpha(color: string): number {
  const m = /^rgba\([^,]+,[^,]+,[^,]+,\s*([\d.]+)\)$/.exec(color);
  return m ? Number(m[1]) : 1;
}
