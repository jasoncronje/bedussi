/** Takes over the phone while this profile's alarm rings on the bed (AlarmRingingView.swift). */

import { alarmBelongsTo, ringingAlarm, type ActiveAlarm, type HubState } from '@bedussi/hub-client';
import { useEffect, useState } from 'react';
import { Animated, Pressable, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { numeral, useTheme } from '@/design';
import { clockText, timeText, zonePhrase } from '@/design/format';

import { Glass } from '../Glass';
import * as Haptics from '../haptics';
import { soundName } from '../model';
import { useSettings } from '../settings';
import { OptionalGradient } from '../Sky';
import { Caps, T } from '../Text';
import { useBed } from '../useBed';
import { useNow } from '../useNow';

const snoozeMinutes = 9;

function Ringing({ state, active }: { state: HubState; active: ActiveAlarm }) {
  const { colors } = useTheme();
  const { send, error } = useBed();
  const insets = useSafeAreaInsets();
  const now = useNow(1000);
  const [isSending, setSending] = useState(false);
  // A new ring, or a refused tap, frees the keys again.
  const [seen, setSeen] = useState({ startedAtMs: active.startedAtMs, error });
  if (seen.startedAtMs !== active.startedAtMs || seen.error !== error) {
    setSeen({ startedAtMs: active.startedAtMs, error });
    setSending(false);
  }
  useEffect(() => {
    Haptics.mediumImpact();
  }, [active.startedAtMs]);

  const profile = state.profiles.find((p) => alarmBelongsTo(active, p));
  const alarm = profile?.alarms.find((a) => a.id.toLowerCase() === active.id.toLowerCase());
  const heading = active.isNap ? 'Nap over' : alarm ? `Alarm · ${timeText(alarm.time.minutes)}` : 'Alarm';
  const zone = active.sides?.length === 1 ? active.sides[0] : profile?.zone;
  const who = profile ? `${profile.name} · ringing on ${zonePhrase(zone)}` : 'Ringing on the bed';
  const sound = alarm?.soundID ? (soundName(state, alarm.soundID) ?? alarm.soundID) : null;
  const vibrates = alarm?.vibrates ?? true;
  const what = !alarm ? null : vibrates && sound ? `Vibration and ${sound}` : vibrates ? 'Vibration' : sound;
  const left = active.ringingUntilMs ? Math.max(0, active.ringingUntilMs - now.getTime()) : 0;
  const duration = active.ringingUntilMs && active.startedAtMs ? active.ringingUntilMs - active.startedAtMs : left;

  return (
    <View style={[StyleSheet.absoluteFill, { backgroundColor: colors.background }]}>
      <OptionalGradient
        colors={['rgba(230,77,66,0)', 'rgba(230,77,66,0.28)']}
        start={{ x: 0.5, y: 0.35 }}
        end={{ x: 0.5, y: 1 }}
        style={StyleSheet.absoluteFill}
      />
      <View style={[styles.column, { paddingTop: insets.top, paddingBottom: insets.bottom + 24 }]}>
        <Caps style={{ marginTop: 48, textAlign: 'center' }}>{heading}</Caps>
        <View style={styles.middle}>
          <T style={[numeral(128, 'light'), { color: colors.ink }]} numberOfLines={1} adjustsFontSizeToFit>
            {clockText(now)}
          </T>
          <T tone="dim" style={{ marginTop: 4 }}>
            {who}
          </T>
          {what ? (
            <T variant="subheadline" tone="dim" style={{ marginTop: 2 }}>
              {what}
            </T>
          ) : null}
        </View>
        {active.ringingUntilMs ? (
          <View style={{ gap: 8, marginBottom: 28 }}>
            <View style={[styles.capsule, { backgroundColor: colors.line }]}>
              <View style={[styles.capsule, { backgroundColor: colors.warm, width: `${Math.min(1, left / Math.max(1, duration)) * 100}%` }]} />
            </View>
            <T variant="footnote" tone="dim">
              Stops by itself at {clockText(new Date(active.ringingUntilMs))}
            </T>
          </View>
        ) : null}
        <View style={{ gap: 12, opacity: isSending ? 0.5 : 1 }}>
          {profile ? (
            <Pressable
              disabled={isSending}
              onPress={() => {
                setSending(true);
                send({ type: 'snoozeAlarm', alarmId: active.id, minutes: snoozeMinutes });
              }}
              accessibilityRole="button"
            >
              <Glass style={styles.snooze}>
                <T variant="headline">Snooze</T>
                <T variant="footnote" tone="dim">
                  Rings again in {snoozeMinutes} min
                </T>
              </Glass>
            </Pressable>
          ) : null}
          <Pressable
            disabled={isSending}
            onPress={() => {
              setSending(true);
              send({ type: 'stopAlarm', alarmId: active.id });
            }}
            style={[styles.stop, { backgroundColor: colors.ink }]}
            accessibilityRole="button"
          >
            <T variant="headline" tone="background">
              Stop
            </T>
          </Pressable>
        </View>
      </View>
    </View>
  );
}

/** Over the tabs while the ring profile's alarm rings; fades in and out. */
export function AlarmOverlay() {
  const { state, profile } = useBed();
  const { ringProfileID } = useSettings();
  const selected = state?.profiles.find((p) => p.id.toLowerCase() === ringProfileID.toLowerCase());
  // A deleted selection can fall back to the partner for browsing. Keep Stop on the original ring.
  const unmatched = state && ringProfileID && !selected ? ringingAlarm(state, null) : null;
  const ringing = unmatched ?? (state ? ringingAlarm(state, selected ?? profile) : null);
  const fade = useState(() => new Animated.Value(0))[0];
  const [shown, setShown] = useState<ActiveAlarm | null>(ringing);
  if (ringing && (shown?.id !== ringing.id || shown.startedAtMs !== ringing.startedAtMs)) setShown(ringing);
  useEffect(() => {
    Animated.timing(fade, { toValue: ringing ? 1 : 0, duration: 400, useNativeDriver: true }).start(() => {
      if (!ringing) setShown(null);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ringing?.id, ringing?.startedAtMs]);
  if (!state || state.hub.mode !== 'control' || !shown) return null;
  return (
    <Animated.View pointerEvents={ringing ? 'auto' : 'none'} style={[StyleSheet.absoluteFill, { opacity: fade }]}>
      <Ringing key={(ringing ?? shown).id} state={state} active={ringing ?? shown} />
    </Animated.View>
  );
}

const styles = StyleSheet.create({
  column: { flex: 1, paddingHorizontal: 20, width: '100%', maxWidth: 560, alignSelf: 'center' },
  middle: { flex: 1, alignItems: 'center', justifyContent: 'center' },
  capsule: { height: 3, borderRadius: 1.5 },
  snooze: { minHeight: 72, alignItems: 'center', justifyContent: 'center', gap: 2 },
  stop: { minHeight: 60, borderRadius: 12, alignItems: 'center', justifyContent: 'center' },
});
