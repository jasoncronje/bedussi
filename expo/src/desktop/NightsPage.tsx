/**
 * Nights: one row per night for the shown profile, the hub's sessions (time
 * in bed, heart rate) merged with what the logger recorded (coverage, size).
 * Nights imported from Eight Sleep fill in the evenings Bedussi has no time
 * in bed for, marked as Eight Sleep's. A row opens the night. Any source
 * alone still lists its nights.
 */

import { router } from 'expo-router';
import type { ReactNode } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';

import { Glass } from '@/components/Glass';
import { Screen } from '@/components/Screen';
import { importedKey, useImportedNights } from '@/components/sleep/imported';
import { metricText } from '@/components/sleep/metrics';
import { useNights } from '@/components/sleep/useNights';
import { T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { moods, useTheme } from '@/design';
import { clockText, zoneNames } from '@/design/format';
import { byteText, hoursText, nightOf, nightTitle, useLogger, type NightHead } from '@/web/loggerApi';

import { DesktopPage } from './DesktopPage';
import { inBedFor } from './nights';
import { DCaps, dtext, Empty, Loading, tabular, useDesk } from './ui';
import { useDesktop } from './useDesktop';

interface Line {
  day: string;
  inBed: string | null;
  times: string | null;
  hr: string | null;
  recorded: string | null;
  gaps: string | null;
  size: string | null;
  /** The figures are Eight Sleep's: Bedussi has no time in bed for that night. */
  eightSleep: boolean;
}

const pct = (r: number | null | undefined) => (r === null || r === undefined ? null : `${(r * 100).toFixed(r >= 0.999 && r < 1 ? 2 : 1)}%`);

export function NightsPage() {
  const desktop = useDesktop();
  const { profile } = useBed();
  const zone = profile?.zone ?? 'left';
  const { nights: sessions, loading: hubLoading } = useNights(zone);
  const logger = useLogger<{ nights: NightHead[] }>('/api/nights', 120_000);
  const imports = useImportedNights(profile?.id);

  const byDay = new Map<string, Line>();
  const line = (day: string) => {
    let l = byDay.get(day);
    if (!l) {
      l = { day, inBed: null, times: null, hr: null, recorded: null, gaps: null, size: null, eightSleep: false };
      byDay.set(day, l);
    }
    return l;
  };
  for (const n of logger.data?.nights ?? []) {
    const l = line(n.night);
    const bed = inBedFor(n, zone);
    if (bed?.inMs && bed.outMs) {
      l.inBed = hoursText(bed.inBedMs);
      l.times = `${clockText(new Date(bed.inMs))} to ${clockText(new Date(bed.outMs))}`;
    }
    l.recorded = n.pending ? 'Working it out…' : pct(n.coverage?.ratio);
    l.gaps = n.gapCount ? `${n.gapCount} ${n.gapCount === 1 ? 'gap' : 'gaps'}` : n.pending ? null : 'no gaps';
    l.size = byteText(n.rawBytes);
  }
  for (const s of sessions) {
    const l = line(nightOf(s.inMs));
    l.inBed = hoursText(s.inBedMs || s.outMs - s.inMs);
    l.times = `${clockText(new Date(s.inMs))} to ${clockText(new Date(s.outMs))}${s.exits ? ` · ${s.exits} ${s.exits === 1 ? 'exit' : 'exits'}` : ''}`;
    l.hr = s.summary.hr ? metricText('heartRate', s.summary.hr.avg) : null;
  }
  for (const n of imports.nights) {
    const l = line(importedKey(n));
    if (l.inBed !== null) continue; // Bedussi's own night wins
    l.inBed = hoursText(n.presenceEndMs - n.presenceStartMs);
    l.times = `${clockText(new Date(n.presenceStartMs))} to ${clockText(new Date(n.presenceEndMs))}`;
    l.hr = n.heartRate ? metricText('heartRate', n.heartRate) : null;
    l.eightSleep = true;
  }
  const lines = [...byDay.values()].sort((a, b) => b.day.localeCompare(a.day));
  const loading = lines.length === 0 && (hubLoading || logger.loading || imports.loading);
  const list = loading ? <Loading /> : lines.length ? <Table lines={lines} wide={desktop} /> : <Empty>No nights yet.</Empty>;

  if (!desktop) {
    return (
      <Screen title="Nights" mood={moods.night}>
        {list}
      </Screen>
    );
  }
  return (
    <DesktopPage title="Nights" meta={profile ? `${profile.name} · ${zoneNames[profile.zone]}` : undefined} mood={moods.night} groundHeight={420} groundAt="55% 0%" maxWidth={1080}>
      {logger.error && !logger.data ? (
        <T style={[dtext(13), { marginBottom: 12 }]} tone="dim">
          The logger didn&apos;t answer ({logger.error}); these are the hub&apos;s nights only.
        </T>
      ) : null}
      {list}
    </DesktopPage>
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
          <Cell>
            <DCaps>Heart rate</DCaps>
          </Cell>
          <Cell right>
            <DCaps>Recorded</DCaps>
          </Cell>
          <Cell right>
            <DCaps>Size</DCaps>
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
          {wide ? (
            <>
              <Cell>
                <T style={main} tone={l.hr ? 'ink' : 'faint'}>
                  {l.hr ?? '–'}
                </T>
              </Cell>
              <Cell right>
                <T style={main} tone={l.recorded ? 'ink' : 'faint'}>
                  {l.recorded ?? 'Not recorded'}
                </T>
                {l.gaps ? (
                  <T style={sub} tone="dim">
                    {l.gaps}
                  </T>
                ) : null}
              </Cell>
              <Cell right>
                <T style={main} tone={l.size ? 'ink' : 'faint'}>
                  {l.size ?? '–'}
                </T>
              </Cell>
            </>
          ) : (
            <Cell right>
              <T style={main} tone="dim">
                {l.hr ?? ''}
              </T>
            </Cell>
          )}
        </Pressable>
      ))}
    </Glass>
  );
}

const styles = StyleSheet.create({
  table: { paddingVertical: 4, overflow: 'hidden' },
  row: { flexDirection: 'row', alignItems: 'center', gap: 16, minHeight: 56, paddingHorizontal: 20, paddingVertical: 8 },
  headRow: { minHeight: 40, borderBottomWidth: StyleSheet.hairlineWidth },
});
