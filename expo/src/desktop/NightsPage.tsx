/**
 * Nights: the shown profile's sleep, one row per night: time in bed and
 * heart rate from the hub's sessions, with the logger's in-bed times where
 * the hub has none. Nights imported from Eight Sleep fill in the evenings
 * Bedussi has no time in bed for, marked as Eight Sleep's. On desktop a
 * trend of both sits above the table. A row opens the night. Any source
 * alone still lists its nights. How well the logger recorded each night is
 * on the Recording page. Above the table, once a night is scored: the sleep
 * detector's tally against Eight Sleep (`sleepShadow`, ./sleepVerdict.ts).
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import { router } from 'expo-router';
import type { ReactNode } from 'react';
import { Pressable, StyleSheet, View, type ViewStyle } from 'react-native';

import { Glass } from '@/components/Glass';
import { Screen } from '@/components/Screen';
import { importedKey, useImportedNights } from '@/components/sleep/imported';
import { metricText } from '@/components/sleep/metrics';
import { useNights } from '@/components/sleep/useNights';
import { T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { moods, useTheme } from '@/design';
import { clockText, zoneNames } from '@/design/format';
import { hoursText, nightOf, nightTitle, useLogger, type NightsAnswer } from '@/web/loggerApi';

import { DesktopPage } from './DesktopPage';
import { inBedFor } from './nights';
import { NightsTrend } from './NightsTrend';
import { signedMinutes, tallyFor, type ZoneTally } from './sleepVerdict';
import { DCaps, DPanel, dtext, Empty, Loading, tabular, useDesk } from './ui';
import { useDesktop } from './useDesktop';

interface Line {
  day: string;
  inBed: string | null;
  inBedMs: number | null;
  times: string | null;
  hr: string | null;
  hrBpm: number | null;
  /** The figures are Eight Sleep's: Bedussi has no time in bed for that night. */
  eightSleep: boolean;
}

export function NightsPage() {
  const desktop = useDesktop();
  const { profile } = useBed();
  const zone = profile?.zone ?? 'left';
  const { nights: sessions, loading: hubLoading } = useNights(zone);
  const logger = useLogger<NightsAnswer>('/api/nights', 120_000);
  const imports = useImportedNights(profile?.id);

  const byDay = new Map<string, Line>();
  const line = (day: string) => {
    let l = byDay.get(day);
    if (!l) {
      l = { day, inBed: null, inBedMs: null, times: null, hr: null, hrBpm: null, eightSleep: false };
      byDay.set(day, l);
    }
    return l;
  };
  for (const n of logger.data?.nights ?? []) {
    const l = line(n.night);
    const bed = inBedFor(n, zone);
    if (bed?.inMs && bed.outMs) {
      l.inBed = hoursText(bed.inBedMs);
      l.inBedMs = bed.inBedMs;
      l.times = `${clockText(new Date(bed.inMs))} to ${clockText(new Date(bed.outMs))}`;
    }
  }
  for (const s of sessions) {
    const l = line(nightOf(s.inMs));
    l.inBedMs = s.inBedMs || s.outMs - s.inMs;
    l.inBed = hoursText(l.inBedMs);
    l.times = `${clockText(new Date(s.inMs))} to ${clockText(new Date(s.outMs))}${s.exits ? ` · ${s.exits} ${s.exits === 1 ? 'exit' : 'exits'}` : ''}`;
    l.hr = s.summary.hr ? metricText('heartRate', s.summary.hr.avg) : null;
    l.hrBpm = s.summary.hr?.avg ?? null;
  }
  for (const n of imports.nights) {
    const l = line(importedKey(n));
    if (l.inBed !== null) continue; // Bedussi's own night wins
    l.inBedMs = n.presenceEndMs - n.presenceStartMs;
    l.inBed = hoursText(l.inBedMs);
    l.times = `${clockText(new Date(n.presenceStartMs))} to ${clockText(new Date(n.presenceEndMs))}`;
    l.hr = n.heartRate ? metricText('heartRate', n.heartRate) : null;
    l.hrBpm = n.heartRate || null;
    l.eightSleep = true;
  }
  const lines = [...byDay.values()].sort((a, b) => b.day.localeCompare(a.day));
  const loading = lines.length === 0 && (hubLoading || logger.loading || imports.loading);
  const list = loading ? <Loading /> : lines.length ? <Table lines={lines} wide={desktop} /> : <Empty>No nights yet.</Empty>;
  // The sleep detector's tally against Eight Sleep; nothing until a night is scored.
  const tally = tallyFor(logger.data?.sleepShadow, zone);

  if (!desktop) {
    return (
      <Screen title="Nights" mood={moods.night}>
        {list}
        {tally ? <SleepTallyPanel tally={tally} style={{ marginTop: 20 }} /> : null}
      </Screen>
    );
  }
  return (
    <DesktopPage title="Nights" meta={profile ? `${profile.name} · ${zoneNames[profile.zone]}` : undefined} mood={moods.night} groundHeight={420} groundAt="55% 0%">
      {logger.error && !logger.data ? (
        <T style={[dtext(13), { marginBottom: 12 }]} tone="dim">
          The logger didn&apos;t answer ({logger.error}); these are the hub&apos;s nights only.
        </T>
      ) : null}
      {lines.length > 1 ? (
        <NightsTrend nights={[...lines].reverse().map((l) => ({ day: l.day, inBedMs: l.inBedMs, hr: l.hrBpm, eightSleep: l.eightSleep }))} />
      ) : null}
      {tally ? <SleepTallyPanel tally={tally} style={{ marginBottom: 20 }} /> : null}
      {list}
    </DesktopPage>
  );
}

const shortDay = (day: string) => {
  const [y, m, d] = day.split('-').map(Number);
  return new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', timeZone: 'UTC' }).format(new Date(Date.UTC(y!, m! - 1, d!)));
};

/**
 * The sleep detector in shadow mode against Eight Sleep: on how many of the
 * last 14 scored nights its sleep onset was within the limit, the pass mark,
 * each night's onset error (a tick or a cross, so it reads without colour),
 * and the other onset rules on the same nights. A night opens its page.
 */
function SleepTallyPanel({ tally, style }: { tally: ZoneTally; style?: ViewStyle }) {
  const desk = useDesk();
  const { colors } = desk;
  return (
    <DPanel title="Sleep detection" style={[styles.tally, style]}>
      <View style={styles.tallyHead}>
        <T style={[dtext(28, 'semibold', 34), tabular, { letterSpacing: -0.6 }]}>
          {tally.within} of {tally.scored}
        </T>
        <View style={{ flex: 1, minWidth: 220 }}>
          <T style={dtext(14, 'regular', 20)}>
            {tally.scored === 1 ? 'night' : 'nights'} the detector&apos;s sleep onset was within {tally.limitMin} minutes of Eight Sleep&apos;s.
          </T>
          <T style={dtext(13, 'regular', 18)} color={desk.off}>
            Shadow mode passes at {tally.needed} of {tally.of} nights.
          </T>
        </View>
      </View>
      <View style={styles.tallyNights}>
        {tally.nights.map((n) => (
          <Pressable
            key={`${n.night}${n.side ?? ''}`}
            onPress={() => router.push({ pathname: '/nights/[day]', params: { day: n.night } })}
            accessibilityRole="link"
            accessibilityLabel={`${nightTitle(n.night)}: ${signedMinutes(n.onsetErrorMin)} minutes, ${n.within ? 'within the limit' : 'outside the limit'}`}
            style={({ hovered }: { hovered?: boolean }) => [styles.tallyNight, { backgroundColor: hovered ? desk.hover : desk.key }]}
          >
            {/* Ink, not the grey: on the cell's fill the grey falls just under 4.5:1. */}
            <T style={[dtext(12, 'regular', 16), tabular]}>{shortDay(n.night)}</T>
            <View style={styles.tallyValue}>
              <Ionicons name={n.within ? 'checkmark' : 'close'} size={13} color={colors.ink} />
              <T style={[dtext(14, 'semibold', 20), tabular]}>{signedMinutes(n.onsetErrorMin)}</T>
            </View>
          </Pressable>
        ))}
      </View>
      <T style={[dtext(12, 'regular', 16), { marginTop: 10 }]} color={desk.off}>
        Minutes after (+) or before (−) Eight Sleep. A tick is within {tally.limitMin} minutes.
      </T>
      {tally.variants.length ? (
        <View style={[styles.tallyRules, { borderTopColor: colors.line }]}>
          <DCaps>Other rules, same nights</DCaps>
          <View style={styles.tallyRuleList}>
            {tally.variants.map((v) => (
              <View key={v.name} style={styles.tallyRule}>
                <T style={dtext(13, 'regular', 18)} color={desk.off}>
                  {v.title}
                </T>
                <T style={[dtext(13, 'semibold', 18), tabular]}>
                  {v.within} of {v.scored}
                </T>
              </View>
            ))}
          </View>
        </View>
      ) : null}
    </DPanel>
  );
}

function Cell({ children, flex = 1, right }: { children: ReactNode; flex?: number; right?: boolean }) {
  return <View style={{ flex, alignItems: right ? 'flex-end' : 'flex-start', gap: 1 }}>{children}</View>;
}

function Table({ lines, wide }: { lines: Line[]; wide: boolean }) {
  const desk = useDesk();
  const { colors } = useTheme();
  const main = [dtext(14, 'semibold', 20), tabular];
  const sub = [dtext(12, 'regular', 16), tabular];
  return (
    <Glass style={styles.table}>
      {wide ? (
        <View style={[styles.row, styles.headRow, { borderBottomColor: colors.line }]}>
          <Cell flex={1.3}>
            <DCaps>Night</DCaps>
          </Cell>
          <Cell flex={1.5}>
            <DCaps>In bed</DCaps>
          </Cell>
          <Cell right>
            <DCaps>Heart rate</DCaps>
          </Cell>
        </View>
      ) : null}
      {lines.map((l, i) => (
        <Pressable
          key={l.day}
          onPress={() => router.push({ pathname: '/nights/[day]', params: { day: l.day } })}
          accessibilityRole="link"
          accessibilityLabel={nightTitle(l.day)}
          style={({ hovered }: { hovered?: boolean }) => [
            styles.row,
            i > 0 && { borderTopWidth: StyleSheet.hairlineWidth, borderTopColor: colors.line },
            hovered && { backgroundColor: desk.key },
          ]}
        >
          <Cell flex={1.3}>
            <T style={dtext(14, 'semibold', 20)}>{nightTitle(l.day)}</T>
            {l.eightSleep ? (
              <T style={sub} tone="dim">
                Eight Sleep
              </T>
            ) : null}
          </Cell>
          <Cell flex={1.5}>
            <T style={main} tone={l.inBed ? 'ink' : 'faint'}>
              {l.inBed ?? '–'}
            </T>
            {l.times ? (
              <T style={sub} tone="dim">
                {l.times}
              </T>
            ) : null}
          </Cell>
          <Cell right>
            <T style={main} tone={l.hr ? (wide ? 'ink' : 'dim') : 'faint'}>
              {l.hr ?? (wide ? '–' : '')}
            </T>
          </Cell>
        </Pressable>
      ))}
    </Glass>
  );
}

const styles = StyleSheet.create({
  table: { paddingVertical: 4, overflow: 'hidden' },
  row: { flexDirection: 'row', alignItems: 'center', gap: 16, minHeight: 56, paddingHorizontal: 20, paddingVertical: 8 },
  headRow: { minHeight: 40, borderBottomWidth: StyleSheet.hairlineWidth },
  tally: { paddingBottom: 16 },
  tallyHead: { flexDirection: 'row', alignItems: 'center', flexWrap: 'wrap', columnGap: 20, rowGap: 6, paddingTop: 14 },
  tallyNights: { flexDirection: 'row', flexWrap: 'wrap', gap: 8, marginTop: 14 },
  tallyNight: { minWidth: 68, paddingVertical: 6, paddingHorizontal: 10, borderRadius: 8, gap: 1 },
  tallyValue: { flexDirection: 'row', alignItems: 'center', gap: 4 },
  tallyRules: { marginTop: 14, paddingTop: 12, borderTopWidth: StyleSheet.hairlineWidth, gap: 6 },
  tallyRuleList: { flexDirection: 'row', flexWrap: 'wrap', columnGap: 28, rowGap: 4 },
  tallyRule: { flexDirection: 'row', gap: 8 },
});
