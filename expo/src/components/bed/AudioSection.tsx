/** The sound that is playing or will play, with play and stop (AudioSection.swift). */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { HubState, Profile } from '@bedussi/hub-client';
import { useEffect, useState } from 'react';
import { Animated, StyleSheet, View } from 'react-native';

import { useTheme } from '@/design';
import { clockText, timerMinutes } from '@/design/format';
import { isMockHub } from '@/dev/MockHub';

import { GlassKey } from '../Controls';
import { Panel } from '../Glass';
import { Hairline, SectionHeader } from '../Row';
import { T } from '../Text';
import { useBed } from '../useBed';

/** The waveform while a sound plays, breathing like .symbolEffect(.variableColor). */
export function Playing() {
  const { colors } = useTheme();
  const pulse = useState(() => new Animated.Value(0.4))[0];
  useEffect(() => {
    const loop = Animated.loop(
      Animated.sequence([
        Animated.timing(pulse, { toValue: 1, duration: 700, useNativeDriver: true }),
        Animated.timing(pulse, { toValue: 0.4, duration: 700, useNativeDriver: true }),
      ]),
    );
    loop.start();
    return () => loop.stop();
  }, [pulse]);
  return (
    <Animated.View style={{ opacity: pulse }}>
      <Ionicons name="pulse" size={24} color={colors.ink} />
    </Animated.View>
  );
}

export function AudioSection({ state, profile }: { state: HubState; profile: Profile }) {
  const { send } = useBed();
  const speaker = state.speaker;
  const shownID = speaker.playingId ?? profile.audio?.soundID ?? null;
  // An alarm tone plays during an alarm or its preview.
  const sound = [...speaker.soundscapes, ...speaker.alarmTones].find((s) => s.id === shownID) ?? speaker.soundscapes[0] ?? null;
  const isPlaying = speaker.playingId !== null;

  let status = 'Off';
  if (isPlaying && speaker.stopsAtMs) status = `Stops ${clockText(new Date(speaker.stopsAtMs))}`;
  else if (isPlaying) status = 'Playing';
  else if (profile.audio?.playsAtBedtime && isMockHub) status = 'Starts at bedtime';

  return (
    <Panel>
      <SectionHeader title="Audio" href="/audio" />
      <Hairline style={{ marginBottom: 16 }} />
      <View style={styles.row}>
        {isPlaying ? <Playing /> : null}
        <View style={styles.text}>
          <T variant="title3">{sound?.name ?? 'No sounds'}</T>
          <T variant="subheadline" tone="dim">
            {status}
          </T>
        </View>
        {sound ? (
          <GlassKey
            symbol={isPlaying ? 'pause.fill' : 'play.fill'}
            label={isPlaying ? 'Stop' : `Play ${sound.name}`}
            size={56}
            onPress={() => send(isPlaying ? { type: 'stopSound' } : { type: 'playSound', id: sound.id, minutes: timerMinutes(profile.audio?.minutes ?? 30) })}
          />
        ) : null}
      </View>
    </Panel>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: 12, paddingBottom: 12 },
  text: { flex: 1, gap: 4 },
});
