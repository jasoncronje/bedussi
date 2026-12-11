/** One profile's nights: a week of days, time in bed, then what was measured (SleepView.swift). */

import { Redirect } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Pressable, StyleSheet, View } from 'react-native';

import { Panel } from '@/components/Glass';
import * as Haptics from '@/components/haptics';
import { ProfileToolbar } from '@/components/ProfileToolbar';
import { LinkRow } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { metricNames, metrics, metricStat, metricSymbols, metricText } from '@/components/sleep/metrics';
import { useNights } from '@/components/sleep/useNights';
import { Caps, T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { useDesktop } from '@/desktop/useDesktop';
import { moods, numeral, useTheme } from '@/design';
import { clockText } from '@/design/format';

const narrowDays = ['S', 'M', 'T', 'W', 'T', 'F', 'S'];

export default function SleepScreen() {
  // The web's desktop layout has Nights in the sidebar instead (always false on native).
  return useDesktop() ? <Redirect href="/nights" /> : <PhoneSleep />;
}

function PhoneSleep() {
  const { colors } = useTheme();
  const { profile } = useBed();
  const { nights: all, loading } = useNights(profile?.zone ?? 'left');
  const [selectedID, setSelectedID] = useState<number | null>(null);
  if (!profile) return null;
  const nights = all.slice(-7);
  const night = nights.find((n) => n.id === selectedID) ?? nights[nights.length - 1] ?? null;
  const minutes = night ? Math.floor((night.outMs - night.inMs) / 60000) : 0;

  return (
    <Screen mood={moods.night} inTabs header={<ProfileToolbar />}>
      <View style={styles.week}>
        {nights.map((item) => {
          const isOn = item.id === night?.id;
          const hours = (item.outMs - item.inMs) / 3600000;
          return (
            <Pressable
              key={item.id}
              style={styles.day}
              onPress={() => {
                if (!isOn) Haptics.selection();
                setSelectedID(item.id);
              }}
              accessibilityRole="button"
              accessibilityState={{ selected: isOn }}
              accessibilityLabel={new Date(item.outMs).toDateString()}
            >
              <View style={styles.barBox}>
                <View style={[styles.bar, { height: Math.max(hours * 7, 8), backgroundColor: isOn ? colors.ink : colors.faint }]} />
              </View>
              <T variant="caption" weight="semibold" color={isOn ? colors.ink : colors.faint}>
                {narrowDays[new Date(item.outMs).getDay()]}
              </T>
            </Pressable>
          );
        })}
      </View>

      {night ? (
        <>
          <Caps style={{ textAlign: 'center', marginTop: 40 }}>In bed</Caps>
          <T style={[numeral(88, 'semibold'), { letterSpacing: -2, textAlign: 'center', color: colors.ink }]} numberOfLines={1} adjustsFontSizeToFit>
            {Math.floor(minutes / 60)}:{String(minutes % 60).padStart(2, '0')}
          </T>
          <T variant="subheadline" tone="dim" style={{ textAlign: 'center', marginBottom: 28, fontVariant: ['tabular-nums'] }}>
            {clockText(new Date(night.inMs))} to {clockText(new Date(night.outMs))}
            {night.source === 'free-sleep' ? ' · imported' : ''}
          </T>
          <Panel>
            {metrics.map((metric, index) => {
              const stat = metricStat(metric, night);
              return (
                <LinkRow
                  key={metric}
                  title={metricNames[metric]}
                  icon={metricSymbols[metric]}
                  showsLine={index > 0}
                  value={stat ? metricText(metric, stat.avg) : null}
                  href={{ pathname: '/metric/[metric]', params: { metric, night: String(night.id) } }}
                />
              );
            })}
          </Panel>
        </>
      ) : loading ? (
        <ActivityIndicator color={colors.dim} style={{ marginTop: 120 }} />
      ) : (
        <T tone="dim" style={{ textAlign: 'center', marginTop: 120 }}>
          No nights yet
        </T>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  week: { flexDirection: 'row', paddingTop: 28 },
  day: { flex: 1, alignItems: 'center', gap: 8 },
  barBox: { height: 70, justifyContent: 'flex-end' },
  bar: { width: 6, borderRadius: 2 },
});
