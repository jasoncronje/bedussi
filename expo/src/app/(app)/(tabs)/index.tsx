/** Home: temperature, the next alarm, then Elevation, Audio and a short list (BedView.swift). */

import { useState } from 'react';
import { StyleSheet, View } from 'react-native';

import { AlarmSection } from '@/components/bed/AlarmSection';
import { AudioSection } from '@/components/bed/AudioSection';
import { PresetPicker } from '@/components/bed/PresetPicker';
import { ProfileClaimSection } from '@/components/bed/SideClaimCard';
import { TemperatureSection } from '@/components/bed/TemperatureSection';
import { ToggleRow } from '@/components/Controls';
import { Panel } from '@/components/Glass';
import * as Haptics from '@/components/haptics';
import { isRunning, profileSide, target } from '@/components/model';
import { ProfileToolbar } from '@/components/ProfileToolbar';
import { Action, Hairline, LinkRow, Row, SectionHeader } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { Ground } from '@/components/Sky';
import { TimeSheet } from '@/components/TimeSheet';
import { useBed } from '@/components/useBed';
import { useNow } from '@/components/useNow';
import { DesktopBed } from '@/desktop/DesktopBed';
import { useDesktop } from '@/desktop/useDesktop';
import { moodForTemperature, moods } from '@/design';
import { countdown, timeText } from '@/design/format';

export default function BedScreen() {
  // The web's desktop layout has its own Bed page (always false on native).
  return useDesktop() ? <DesktopBed /> : <PhoneBed />;
}

function PhoneBed() {
  const { state, profile, send, save, canControl } = useBed();
  const now = useNow();
  const [pending, setPending] = useState<number | null>(null);
  const [pickingBedtime, setPickingBedtime] = useState(false);
  if (!state || !profile) return null;

  const side = state[profileSide(profile.zone)];
  const coolFastUntil = state.coolFastUntilMs[profileSide(profile.zone) === 'left' ? 0 : 1];
  const mood = side.isOn ? moodForTemperature(pending ?? side.targetLevel ?? 0, state.limits) : moods.off;
  const running = isRunning(profile) && canControl;

  return (
    <View style={styles.fill}>
      <Ground mood={mood} />
      <Screen clear inTabs header={<ProfileToolbar />}>
        <View style={styles.stack}>
          <TemperatureSection
            profile={profile}
            side={side}
            coolFastUntil={coolFastUntil}
            limits={state.limits}
            now={now}
            pending={pending}
            setPending={setPending}
          />
          <ProfileClaimSection state={state} profile={profile} />
          <View style={styles.panels}>
            <AlarmSection state={state} profile={profile} now={now} />
            {state.presets.length > 0 ? (
              <Panel>
                <SectionHeader title="Elevation" href="/elevation" />
                <Hairline />
                <View style={{ paddingVertical: 16 }}>
                  <PresetPicker state={state} onMove={(p) => send({ type: 'moveBase', head: p.head, feet: p.feet })} />
                </View>
              </Panel>
            ) : null}
            {state.speaker.soundscapes.length > 0 ? <AudioSection state={state} profile={profile} /> : null}
            <Panel>
              <LinkRow title="Bedtime" showsLine={false} value={timeText(profile.night.bedtime.minutes)} onPress={() => setPickingBedtime(true)} />
              {profile.napEndsAt ? (
                <Row
                  title="Nap"
                  subtitle={`Alarm ${countdown(profile.napEndsAt, now)}`}
                  trailing={<Action title="Stop" onPress={() => send({ type: 'cancelNap', profileId: profile.id })} />}
                />
              ) : (
                <Row
                  title="Nap"
                  subtitle="20 min, then an alarm"
                  trailing={
                    <Action
                      title="Start"
                      disabled={!running}
                      onPress={() => {
                        Haptics.success();
                        send({ type: 'startNap', profileId: profile.id, minutes: 20 });
                      }}
                    />
                  }
                />
              )}
              {coolFastUntil ? (
                <Row
                  title="Cool fast"
                  subtitle={`Ends ${countdown(coolFastUntil, now)}`}
                  trailing={
                    <Action
                      title="Stop"
                      onPress={() => {
                        const t = target(profile, now);
                        send({ type: 'setLevel', zone: profile.zone, level: t?.level ?? 0 });
                        if (!t) send({ type: 'setPower', zone: profile.zone, isOn: false });
                      }}
                    />
                  }
                />
              ) : (
                <Row
                  title="Cool fast"
                  subtitle="Coldest for 30 min"
                  trailing={
                    <Action
                      title="Start"
                      disabled={!running}
                      onPress={() => {
                        Haptics.success();
                        send({ type: 'coolFast', zone: profile.zone, minutes: 30 });
                      }}
                    />
                  }
                />
              )}
              <ToggleRow title="Away" subtitle="Pauses everything" value={profile.isAway} onChange={(isAway) => save(profile, (p) => ({ ...p, isAway }))} />
            </Panel>
          </View>
        </View>
      </Screen>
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
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  stack: { gap: 24, paddingTop: 8 },
  panels: { gap: 12 },
});

