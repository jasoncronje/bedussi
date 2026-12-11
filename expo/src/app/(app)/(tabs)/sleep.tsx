/**
 * One profile's nights: a week of days, time in bed, then what was measured
 * (SleepView.swift). Nights imported from Eight Sleep fill in the evenings
 * the hub has none of, marked under the time in bed.
 */

import { Redirect } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Pressable, StyleSheet, View } from 'react-native';

import { Panel } from '@/components/Glass';
import * as Haptics from '@/components/haptics';
import { ProfileToolbar } from '@/components/ProfileToolbar';
import { LinkRow } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { importedAverage, mergeNights, useImportedNights } from '@/components/sleep/imported';
import { metricNames, metrics, metricStat, metricSymbols, metricText } from '@/components/sleep/metrics';
import { hasSessionEdits } from '@/components/sleep/sessionEdits';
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
  const { profile, state } = useBed();
  const { nights: sessions, loading: hubLoading } = useNights(profile?.zone ?? 'left');
  const { nights: imported, loading: importLoading } = useImportedNights(profile?.id);
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  if (!profile) return null;
  const loading = hubLoading || importLoading;
  const nights = mergeNights(sessions, imported).slice(-7);
  const night = nights.find((n) => n.key === selectedKey) ?? nights[nights.length - 1] ?? null;
  const minutes = night ? Math.floor((night.outMs - night.inMs) / 60000) : 0;

  return (
    <Screen mood={moods.night} inTabs header={<ProfileToolbar />}>
      <View style={styles.week}>
        {nights.map((item) => {
          const isOn = item.key === night?.key;
          const hours = (item.outMs - item.inMs) / 3600000;
          return (
            <Pressable
              key={item.key}
              style={styles.day}
              onPress={() => {
                if (!isOn) Haptics.selection();
                setSelectedKey(item.key);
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
            {night.source === 'eightSleep' ? ' · Eight Sleep' : night.session.source === 'free-sleep' ? ' · imported' : ''}
            {night.source === 'bedussi' && night.session.edited ? ' · edited' : ''}
          </T>
          <Panel>
            {/* Imported nights have no movement. */}
            {metrics.filter((metric) => metric !== 'movement' || night.source === 'bedussi').map((metric, index) => {
              const avg = night.source === 'bedussi' ? (metricStat(metric, night.session)?.avg ?? null) : importedAverage(night.imported, metric);
              return (
                <LinkRow
                  key={metric}
                  title={metricNames[metric]}
                  icon={metricSymbols[metric]}
                  showsLine={index > 0}
                  value={avg === null ? null : metricText(metric, avg)}
                  href={{ pathname: '/metric/[metric]', params: { metric, night: night.source === 'bedussi' ? String(night.session.id) : night.key } }}
                />
              );
            })}
          </Panel>
          {/* The hub's own nights can be fixed by hand, on a hub that has hand edits. */}
          {night.source === 'bedussi' && hasSessionEdits(state) ? (
            <Panel style={{ marginTop: 12 }}>
              <LinkRow
                title="Fix this night"
                subtitle="Change its times, make it a nap or delete it"
                icon="pencil"
                showsLine={false}
                href={{ pathname: '/session/[id]', params: { id: String(night.session.id) } }}
              />
            </Panel>
          ) : null}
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
