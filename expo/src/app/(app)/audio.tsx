/** Play a sound now, and choose what starts at bedtime (AudioView.swift). */

import Ionicons from '@expo/vector-icons/Ionicons';
import { Pressable, StyleSheet, View } from 'react-native';

import { CommitSlider, Dropdown, GlassKey, ToggleRow } from '@/components/Controls';
import { Panel } from '@/components/Glass';
import { Row, SectionLabel } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { T } from '@/components/Text';
import { Playing } from '@/components/bed/AudioSection';
import { soundName } from '@/components/model';
import { useBed } from '@/components/useBed';
import { isMockHub } from '@/dev/MockHub';
import { useTheme } from '@/design';
import { clockText, stopAfterText, timerMinutes } from '@/design/format';

export default function AudioScreen() {
  const { state, profile, send, save } = useBed();
  const { colors } = useTheme();
  if (!state || !profile) return null;

  const speaker = state.speaker;
  const sounds = speaker.soundscapes;
  const audio = profile.audio ?? { playsAtBedtime: false, soundID: null, minutes: 30 };
  const shownID = speaker.playingId ?? audio.soundID ?? sounds[0]?.id ?? null;
  const isPlaying = speaker.playingId !== null;
  /** The demo bed plays its sound at bedtime itself; a real hub only stores the choice (BedStore.playsAudioAtBedtime). */
  const playsAudioAtBedtime = isMockHub;

  return (
    <Screen title="Audio">
      <Panel>
        <View style={styles.now}>
          <View style={{ flex: 1, gap: 4 }}>
            <T variant="title" weight="light">
              {(shownID && soundName(state, shownID)) ?? 'No sounds'}
            </T>
            <T variant="subheadline" tone="dim">
              {speaker.stopsAtMs && isPlaying ? `Stops ${clockText(new Date(speaker.stopsAtMs))}` : isPlaying ? 'Playing' : 'Stopped'}
            </T>
          </View>
          <GlassKey
            symbol={isPlaying ? 'pause.fill' : 'play.fill'}
            label={isPlaying ? 'Stop' : 'Play'}
            size={52}
            onPress={() => {
              if (isPlaying) send({ type: 'stopSound' });
              else if (shownID) send({ type: 'playSound', id: shownID, minutes: timerMinutes(audio.minutes) });
            }}
          />
        </View>
        <View style={styles.volume}>
          <Ionicons name="volume-off" size={13} color={colors.dim} />
          <View style={{ flex: 1 }}>
            <CommitSlider label="Volume" value={speaker.volume} min={0} max={100} onCommit={(volume) => send({ type: 'setVolume', volume: Math.round(volume) })} />
          </View>
          <Ionicons name="volume-high" size={13} color={colors.dim} />
        </View>
        <Dropdown
          title="Stop after"
          selection={audio.minutes}
          valueText={stopAfterText(audio.minutes)}
          options={[...[...new Set([15, 30, 45, 60, 120, audio.minutes])].filter((m) => m > 0).sort((a, b) => a - b), 0].map((m) => ({ value: m, name: stopAfterText(m) }))}
          onSelect={(minutes) => save(profile, (p) => ({ ...p, audio: { ...audio, ...p.audio, minutes } }))}
        />
      </Panel>

      <SectionLabel>Sounds</SectionLabel>
      <Panel>
        {sounds.map((sound, index) => (
          <Pressable key={sound.id} onPress={() => send({ type: 'playSound', id: sound.id, minutes: timerMinutes(audio.minutes) })} accessibilityRole="button">
            <Row title={sound.name} showsLine={index > 0} trailing={sound.id === speaker.playingId ? <Playing /> : null} />
          </Pressable>
        ))}
      </Panel>

      {playsAudioAtBedtime ? (
        <>
          <SectionLabel>Automatic</SectionLabel>
          <Panel>
            <ToggleRow
              title="Play at bedtime"
              showsLine={false}
              value={audio.playsAtBedtime}
              onChange={(isOn) =>
                save(profile, (p) => ({ ...p, audio: { ...audio, ...p.audio, playsAtBedtime: isOn, soundID: p.audio?.soundID ?? shownID } }))
              }
            />
            {audio.playsAtBedtime ? (
              <Dropdown
                title="Plays"
                selection={audio.soundID ?? ''}
                valueText={sounds.find((s) => s.id === audio.soundID)?.name ?? 'Choose'}
                options={sounds.map((s) => ({ value: s.id, name: s.name }))}
                onSelect={(id) => save(profile, (p) => ({ ...p, audio: { ...audio, ...p.audio, soundID: id } }))}
              />
            ) : null}
          </Panel>
        </>
      ) : null}
    </Screen>
  );
}

const styles = StyleSheet.create({
  now: { flexDirection: 'row', alignItems: 'center', paddingTop: 12 },
  volume: { flexDirection: 'row', alignItems: 'center', gap: 12, paddingTop: 20, paddingBottom: 4 },
});
