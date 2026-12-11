/** The three phases and when they start (TemperatureView.swift). */

import type { NightPlan } from '@bedussi/hub-client';
import { useState } from 'react';
import { View } from 'react-native';

import { Dropdown, GlassKey, ToggleRow } from '@/components/Controls';
import { Panel } from '@/components/Glass';
import * as Haptics from '@/components/haptics';
import { LinkRow, Row, SectionLabel } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { T } from '@/components/Text';
import { TimeSheet } from '@/components/TimeSheet';
import { nightPhases, phaseLevel, phaseNames, target, withPhaseLevel, type NightPhase } from '@/components/model';
import { useBed } from '@/components/useBed';
import { useNow } from '@/components/useNow';
import { useSettings } from '@/components/settings';
import { moodForTemperature, numeral, useTheme } from '@/design';
import { formatLevel, minutesText, stepped, timeText } from '@/design/format';

type MinutesKey = 'leadMinutes' | 'nightAfterMinutes' | 'dawnAfterMinutes' | 'offAfterAlarmMinutes';

export default function TemperatureScreen() {
  const { state, profile, save } = useBed();
  const { unit } = useSettings();
  const { colors } = useTheme();
  const now = useNow();
  const [isPickingBedtime, setPickingBedtime] = useState(false);
  if (!state || !profile) return null;

  const night = profile.night;
  const mood = moodForTemperature(target(profile, now)?.level ?? night.nightLevel, state.limits);
  const editNight = (edit: (n: NightPlan) => NightPlan) => save(profile, (p) => ({ ...p, night: edit(p.night) }));

  const starts = (phase: NightPhase) => {
    switch (phase) {
      case 'bedtime':
        return `From ${timeText(night.bedtime.minutes)}`;
      case 'night':
        if (night.followSleep) return 'When asleep';
        return `From ${timeText(night.bedtime.minutes + night.nightAfterMinutes)}`;
      case 'dawn':
        if (night.followSleep) return `${minutesText(night.dawnAfterMinutes)} after sleep`;
        return `From ${timeText(night.bedtime.minutes + night.nightAfterMinutes + night.dawnAfterMinutes)}`;
    }
  };

  const step = (phase: NightPhase, direction: number) => {
    Haptics.selection();
    editNight((n) => withPhaseLevel(n, phase, stepped(unit, phaseLevel(n, phase), direction, state.limits)));
  };

  const minutesRow = (title: string, suffix: string, options: number[], key: MinutesKey) => {
    const value = night[key];
    return (
      <Dropdown
        key={key}
        title={title}
        selection={value}
        valueText={value === 0 ? 'Off' : `${minutesText(value)} ${suffix}`}
        options={[...new Set([...options, value])].sort((a, b) => a - b).map((m) => ({ value: m, name: minutesText(m) }))}
        onSelect={(minutes) => editNight((n) => ({ ...n, [key]: minutes }))}
      />
    );
  };

  return (
    <Screen title="Temperature" mood={mood}>
      <Panel>
        {nightPhases.map((phase) => {
          const level = phaseLevel(night, phase);
          return (
            <Row
              key={phase}
              title={phaseNames[phase]}
              subtitle={starts(phase)}
              showsLine={phase !== 'bedtime'}
              minHeight={72}
              trailing={
                <View style={{ flexDirection: 'row', alignItems: 'center' }}>
                  <GlassKey symbol="minus" label={`${phaseNames[phase]} cooler`} size={44} onPress={() => step(phase, -1)} />
                  <T
                    style={[numeral(28), { width: 64, textAlign: 'center', color: level < 0 ? colors.cool : level > 0 ? colors.warm : colors.ink }]}
                  >
                    {formatLevel(unit, level)}
                  </T>
                  <GlassKey symbol="plus" label={`${phaseNames[phase]} warmer`} size={44} onPress={() => step(phase, 1)} />
                </View>
              }
            />
          );
        })}
      </Panel>

      <SectionLabel>Timing</SectionLabel>
      <Panel>
        <LinkRow title="Bedtime" showsLine={false} value={timeText(night.bedtime.minutes)} onPress={() => setPickingBedtime(true)} />
        {minutesRow('Start early', 'before bedtime', [0, 15, 30, 45, 60], 'leadMinutes')}
        <ToggleRow
          title="Follow sleep"
          subtitle="Night starts at sleep"
          value={night.followSleep ?? false}
          onChange={(on) => editNight((n) => ({ ...n, followSleep: on }))}
        />
        {minutesRow(night.followSleep ? 'Night fallback' : 'Night starts', 'after bedtime', [30, 60, 90, 120], 'nightAfterMinutes')}
        {minutesRow('Dawn starts', night.followSleep ? 'after sleep' : 'after Night', [120, 180, 240, 300, 360], 'dawnAfterMinutes')}
        {minutesRow('Turn off', 'after the alarm', [0, 15, 30, 60], 'offAfterAlarmMinutes')}
      </Panel>

      <TimeSheet
        visible={isPickingBedtime}
        title="Bedtime"
        minutes={night.bedtime.minutes}
        onCancel={() => setPickingBedtime(false)}
        onDone={(minutes) => {
          setPickingBedtime(false);
          editNight((n) => ({ ...n, bedtime: { minutes } }));
        }}
      />
    </Screen>
  );
}
