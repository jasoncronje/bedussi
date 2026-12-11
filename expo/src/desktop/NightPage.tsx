/**
 * One night for the shown profile (mockup A-night, one profile): figures,
 * calm charts on a shared time axis (in bed, asleep, Night to Dawn by sleep
 * and by the clock, movement, heating level, bed temperature, heart rate,
 * breath rate, HRV), then marks, gaps and the night's files. Asleep and
 * Night to Dawn are the sleep detector's verdict (./sleepVerdict.ts); a
 * night from before it ran has neither row.
 * Charts come from the logger's summary; the hub's session fills in the
 * figures when the logger has nothing for that night. A night Bedussi has
 * no time in bed for but Eight Sleep has (imported) shows Eight Sleep's
 * figures and series in the same charts, and says so.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { ImportedNight, Zone } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { useState, type ReactNode } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';

import { Glass } from '@/components/Glass';
import { Screen } from '@/components/Screen';
import { asleepStretches, importedKey, importedSeries, useImportedNights } from '@/components/sleep/imported';
import { metricText, shareText } from '@/components/sleep/metrics';
import { useNights } from '@/components/sleep/useNights';
import { T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { moods, useTheme } from '@/design';
import { clockText, formatLevel, zoneNames } from '@/design/format';
import { useSettings } from '@/components/settings';
import { byteText, hoursText, nightOf, nightTitle, useLogger, type NightHead, type NightSummary } from '@/web/loggerApi';

import { BarPlot, ChartRow, LanePlot, LevelPlot, LinePlot, StageKey, StagePlot, thin, TimeAxis, type Span } from './NightCharts';
import { average, cropSpan, inBedFor, markFor, markText, seriesFor, sessionFor } from './nights';
import { errorText, hasStages, sleepFor, stageMarks, stageText } from './sleepVerdict';
import { Act, DCaps, DPanel, dtext, Empty, Loading, tabular, useDesk } from './ui';
import { DesktopPage } from './DesktopPage';
import { useDesktop } from './useDesktop';

const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? '' : 's'}`;

function spanText(ms: number): string {
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  return s % 60 ? `${m} min ${s % 60} s` : `${m} min`;
}

export function NightPage({ day }: { day: string }) {
  const desktop = useDesktop();
  const { profile } = useBed();
  const zone: Zone = profile?.zone ?? 'left';
  const list = useLogger<{ nights: NightHead[] }>('/api/nights');
  const night = useLogger<NightSummary>(`/api/night/${day}`);
  const { nights: sessions } = useNights(zone);
  const session = sessionFor(sessions, day, nightOf);
  const imports = useImportedNights(profile?.id);
  // Eight Sleep's night stands in only where Bedussi has no time in bed.
  const imported = session || inBedFor(night.data, zone) ? null : (imports.nights.find((n) => importedKey(n) === day) ?? null);

  const days = [
    ...new Set([...(list.data?.nights ?? []).map((n) => n.night), ...sessions.map((s) => nightOf(s.inMs)), ...imports.nights.map(importedKey)]),
  ].sort();
  const at = days.indexOf(day);
  const prev = at > 0 ? days[at - 1] : undefined;
  const next = at >= 0 && at < days.length - 1 ? days[at + 1] : undefined;

  const body =
    night.loading && !session && !imported ? (
      <Loading />
    ) : imported ? (
      <ImportedBody day={day} night={imported} summary={night.data} zone={zone} wide={desktop} />
    ) : (
      <NightBody day={day} zone={zone} summary={night.data} session={session} wide={desktop} />
    );

  if (!desktop) {
    return (
      <Screen title={nightTitle(day)} mood={moods.night}>
        {body}
      </Screen>
    );
  }
  return (
    <DesktopPage
      crumb={{ label: 'Nights', href: '/nights' }}
      title={
        <View style={styles.title}>
          <T style={[dtext(28, 'semibold', 34), { letterSpacing: -0.4 }]} accessibilityRole="header">
            {nightTitle(day)}
          </T>
          <View style={styles.steps}>
            <Step to={prev} label="Previous night" icon="chevron-back" />
            <Step to={next} label="Next night" icon="chevron-forward" />
          </View>
        </View>
      }
      meta={profile ? `${profile.name} · ${zoneNames[profile.zone]}` : undefined}
      mood={moods.night}
      groundHeight={520}
      groundAt="55% 0%"
      groundSpread="70% 80%"
    >
      {body}
    </DesktopPage>
  );
}

function Step({ to, label, icon }: { to: string | undefined; label: string; icon: 'chevron-back' | 'chevron-forward' }) {
  const desk = useDesk();
  return (
    <Pressable
      disabled={!to}
      onPress={() => to && router.replace({ pathname: '/nights/[day]', params: { day: to } })}
      accessibilityRole="button"
      accessibilityLabel={label}
      style={({ hovered }: { hovered?: boolean }) => [styles.step, { backgroundColor: hovered && to ? desk.hover : desk.key, opacity: to ? 1 : 0.4 }]}
    >
      <Ionicons name={icon} size={15} color={desk.colors.ink} />
    </Pressable>
  );
}

function Figure({ label, value, sub }: { label: string; value: string; sub?: string | null }) {
  return (
    <Glass style={styles.fig}>
      <DCaps>{label}</DCaps>
      <T style={[dtext(40, 'semibold', 48), tabular, { letterSpacing: -1.2, marginTop: 6 }]} numberOfLines={1} adjustsFontSizeToFit>
        {value}
      </T>
      <T style={[dtext(13, 'regular', 18), tabular]} tone="dim" numberOfLines={1}>
        {sub ?? ' '}
      </T>
    </Glass>
  );
}

function NightBody({
  day,
  zone,
  summary,
  session,
  wide,
}: {
  day: string;
  zone: Zone;
  summary: NightSummary | undefined;
  session: ReturnType<typeof sessionFor>;
  wide: boolean;
}) {
  const { unit } = useSettings();
  const { state } = useBed();
  const bed = inBedFor(summary, zone);
  const stretches: [number, number][] = bed?.stretches?.length ? bed.stretches : session ? session.stretches : [];
  const inBedMs = bed?.inBedMs ?? session?.inBedMs ?? null;
  const inMs = bed?.inMs ?? session?.inMs ?? null;
  const outMs = bed?.outMs ?? session?.outMs ?? null;
  const exits = bed?.exits ?? session?.exits ?? 0;

  const span: Span | null = summary
    ? cropSpan(summary, zone, stretches)
    : inMs && outMs
      ? { fromMs: inMs - 3_600_000, toMs: outMs + 3_600_000 }
      : null;
  const step = 5 * 60_000;
  const level = summary ? seriesFor(summary, zone, 'targetLevel') : [];
  const bedC = summary ? thin(seriesFor(summary, zone, 'bedC'), step) : [];
  const hr = summary ? thin(seriesFor(summary, zone, 'hr'), step) : [];
  const br = summary ? thin(seriesFor(summary, zone, 'br'), step) : [];
  const hrv = summary ? thin(seriesFor(summary, zone, 'hrv'), step) : [];
  // The share of each 5 minutes spent moving (the logger's `movement` series, 0 to 1).
  const movement = summary ? thin(seriesFor(summary, zone, 'movement'), step) : [];
  const marks = (summary?.markers ?? []).filter(([, text]) => markFor(text, zone));
  const markTimes = marks.map(([t]) => t);
  // The sleep detector's verdict; null for a night from before it ran, which then has no Asleep or Night to Dawn row.
  const verdict = sleepFor(summary?.sleep, zone);
  const clock = (t: number) => clockText(new Date(t));
  const { colors } = useTheme();
  const listed = [...marks.map(([t, text]): [number, string] => [t, markText(text, zone)]), ...(verdict ? stageMarks(verdict, clock) : [])].sort((a, b) => a[0] - b[0]);
  const hrAvg = average(hr, span ?? undefined) ?? session?.summary.hr?.avg ?? null;
  const levelAvg = average(level, span ?? undefined);
  const limit = state ? Math.max(Math.abs(state.limits.minLevel), state.limits.maxLevel) : 100;
  const ratio = summary?.coverage.ratio ?? null;
  const gaps = summary?.coverage.gaps ?? [];

  const fmt = (v: number | null, f: (x: number) => string) => (v === null ? null : f(v));

  return (
    <>
      <View style={[styles.figs, !wide && { flexWrap: 'wrap' }]}>
        <Figure
          label="In bed"
          value={inBedMs === null ? '–' : hoursText(inBedMs)}
          sub={inMs && outMs ? `${clockText(new Date(inMs))} to ${clockText(new Date(outMs))}${exits ? ` · ${plural(exits, 'exit')}` : ''}` : null}
        />
        <Figure
          label="Heart rate"
          value={hrAvg === null ? '–' : String(Math.round(hrAvg))}
          sub={hrAvg === null ? null : `bpm average${session?.summary.hrv ? ` · HRV ${Math.round(session.summary.hrv.avg)} ms` : ''}`}
        />
        <Figure
          label="Recorded"
          value={ratio === null ? '–' : `${(ratio * 100).toFixed(ratio >= 0.999 && ratio < 1 ? 2 : 1)}%`}
          sub={summary ? `${plural(gaps.length, 'gap')} · ${(summary.records / 1e6).toFixed(1)} M records` : 'Not recorded'}
        />
        <Figure label="Size" value={summary ? byteText(summary.rawBytes) : '–'} sub={summary ? `State ${byteText(summary.stateBytes)}` : null} />
      </View>

      {span && summary ? (
        <Glass style={styles.charts}>
          <ChartRow first title="In bed" value={inBedMs === null ? null : hoursText(inBedMs)}>
            <LanePlot stretches={stretches} span={span} />
          </ChartRow>
          {verdict ? (
            <ChartRow title="Asleep" value={verdict.asleepMs ? hoursText(verdict.asleepMs) : null} note={errorText(verdict.score?.onsetErrorMin)}>
              <LanePlot stretches={verdict.stretches} span={span} empty="No sleep seen" />
            </ChartRow>
          ) : null}
          {verdict && hasStages(verdict) ? (
            <ChartRow
              title="Night to Dawn"
              value={null}
              legend={
                <>
                  <StageKey color={colors.accent} name="By sleep" value={stageText(verdict.bySleep, clock)} />
                  <StageKey color={colors.ink} name="By clock" value={stageText(verdict.byClock, clock)} />
                </>
              }
            >
              <StagePlot bySleep={verdict.bySleep} byClock={verdict.byClock} span={span} openToMs={outMs ?? span.toMs} />
            </ChartRow>
          ) : null}
          <ChartRow title="Movement" value={fmt(average(movement, span), shareText)}>
            <BarPlot series={movement} span={span} marks={markTimes} />
          </ChartRow>
          <ChartRow title="Heating level" value={fmt(levelAvg, (v) => formatLevel(unit, Math.round(v)))}>
            <LevelPlot series={level} span={span} marks={markTimes} limit={limit} />
          </ChartRow>
          <ChartRow title="Bed temperature" value={fmt(average(bedC, span), (v) => `${v.toFixed(1)}°`)}>
            <LinePlot series={bedC} span={span} marks={markTimes} />
          </ChartRow>
          <ChartRow title="Heart rate" value={fmt(average(hr, span), (v) => metricText('heartRate', v))}>
            <LinePlot series={hr} span={span} marks={markTimes} />
          </ChartRow>
          <ChartRow title="Breath rate" value={fmt(average(br, span), (v) => metricText('breathingRate', v))}>
            <LinePlot series={br} span={span} marks={markTimes} height={52} />
          </ChartRow>
          <ChartRow title="HRV" value={fmt(average(hrv, span), (v) => metricText('hrv', v))}>
            <LinePlot series={hrv} span={span} marks={markTimes} height={52} />
          </ChartRow>
          <TimeAxis span={span} />
        </Glass>
      ) : (
        <Glass style={[styles.charts, { paddingVertical: 8 }]}>
          <Empty>The logger has no recording for this night.</Empty>
        </Glass>
      )}

      {summary ? (
        <View style={[styles.below, !wide && { flexDirection: 'column' }]}>
          <DPanel title="Marks" style={styles.belowPanel}>
            <Events items={listed.map(([t, text]) => [clock(t), text])} empty="None" />
          </DPanel>
          <DPanel title="Gaps" style={styles.belowPanel}>
            <Events items={gaps.map(([a, b]) => [clockText(new Date(a)), `Raw feed, ${spanText(b - a)}`])} empty="None" />
          </DPanel>
          <Files day={day} summary={summary} />
        </View>
      ) : null}
    </>
  );
}

const hm = (seconds: number | null | undefined) => (seconds === null || seconds === undefined ? null : hoursText(seconds * 1000));

/** A night from Eight Sleep: its figures, its series on the same calm charts, and the logger's files if it recorded. */
function ImportedBody({ day, night, summary, zone, wide }: { day: string; night: ImportedNight; summary: NightSummary | undefined; zone: Zone; wide: boolean }) {
  const hour = 3_600_000;
  const from = new Date(night.presenceStartMs - hour / 2);
  from.setMinutes(0, 0, 0);
  const to = new Date(night.presenceEndMs + hour / 2);
  if (to.getMinutes() || to.getSeconds()) {
    to.setMinutes(0, 0, 0);
    to.setHours(to.getHours() + 1);
  }
  const span: Span = { fromMs: from.getTime(), toMs: to.getTime() };
  const inBed: [number, number][] = [[night.presenceStartMs, night.presenceEndMs]];
  const asleep = asleepStretches(night);
  const bedC = importedSeries(night, 'bedTemperature');
  const hr = importedSeries(night, 'heartRate');
  const br = importedSeries(night, 'breathingRate');
  const hrv = importedSeries(night, 'hrv');
  const fmt = (v: number | null | undefined, f: (x: number) => string) => (v === null || v === undefined ? null : f(v));
  const stages = [night.deepSeconds ? `Deep ${hm(night.deepSeconds)}` : null, night.remSeconds ? `REM ${hm(night.remSeconds)}` : null].filter(Boolean).join(' · ');
  const marks: number[] = [];
  // Eight Sleep keeps some series at 30 to 60 minute steps; draw them through rather than as dots.
  const sparse = 2 * 3600_000;
  const gaps = summary?.coverage.gaps ?? [];

  return (
    <>
      <View style={[styles.figs, !wide && { flexWrap: 'wrap' }]}>
        <Figure
          label="In bed"
          value={hoursText(night.presenceEndMs - night.presenceStartMs)}
          sub={`${clockText(new Date(night.presenceStartMs))} to ${clockText(new Date(night.presenceEndMs))}`}
        />
        <Figure label="Asleep" value={hm(night.sleepSeconds) ?? '–'} sub={stages || null} />
        <Figure
          label="Heart rate"
          value={night.heartRate ? String(Math.round(night.heartRate)) : '–'}
          sub={night.heartRate ? `bpm average${night.hrv ? ` · HRV ${Math.round(night.hrv)} ms` : ''}` : null}
        />
        <Figure label="Sleep score" value={night.score === null || night.score === undefined ? '–' : String(Math.round(night.score))} sub="Eight Sleep's" />
      </View>

      <T style={[dtext(13, 'regular', 18), styles.source]} tone="dim">
        From Eight Sleep, imported to the hub. Bedussi has no time in bed for this night.
      </T>
      <Glass style={styles.charts}>
        <ChartRow first title="In bed" value={hoursText(night.presenceEndMs - night.presenceStartMs)}>
          <LanePlot stretches={inBed} span={span} />
        </ChartRow>
        {asleep.length ? (
          <ChartRow title="Asleep" value={hm(night.sleepSeconds)}>
            <LanePlot stretches={asleep} span={span} />
          </ChartRow>
        ) : null}
        <ChartRow title="Bed temperature" value={fmt(average(bedC, span), (v) => `${v.toFixed(1)}°`)}>
          <LinePlot series={bedC} span={span} marks={marks} maxGapMs={sparse} />
        </ChartRow>
        <ChartRow title="Heart rate" value={fmt(night.heartRate, (v) => metricText('heartRate', v))}>
          <LinePlot series={hr} span={span} marks={marks} maxGapMs={sparse} />
        </ChartRow>
        <ChartRow title="Breath rate" value={fmt(night.breathingRate, (v) => metricText('breathingRate', v))}>
          <LinePlot series={br} span={span} marks={marks} maxGapMs={sparse} height={52} />
        </ChartRow>
        <ChartRow title="HRV" value={fmt(night.hrv, (v) => metricText('hrv', v))}>
          <LinePlot series={hrv} span={span} marks={marks} maxGapMs={sparse} height={52} />
        </ChartRow>
        <TimeAxis span={span} />
      </Glass>

      {summary ? (
        <View style={[styles.below, !wide && { flexDirection: 'column' }]}>
          <DPanel title="Marks" style={styles.belowPanel}>
            <Events
              items={(summary.markers ?? []).filter(([, text]) => markFor(text, zone)).map(([t, text]) => [clockText(new Date(t)), markText(text, zone)])}
              empty="None"
            />
          </DPanel>
          <DPanel title="Gaps" style={styles.belowPanel}>
            <Events items={gaps.map(([a, b]) => [clockText(new Date(a)), `Raw feed, ${spanText(b - a)}`])} empty="None" />
          </DPanel>
          <Files day={day} summary={summary} />
        </View>
      ) : null}
    </>
  );
}

function Events({ items, empty }: { items: [string, string][]; empty: string }) {
  if (!items.length) return <Empty>{empty}</Empty>;
  return (
    <View style={styles.events}>
      {items.map(([time, text], i) => (
        <View key={`${time}${i}`} style={styles.event}>
          <T style={[dtext(14, 'medium', 20), tabular, { width: 96 }]}>{time}</T>
          <T style={[dtext(14, 'regular', 20), { flex: 1 }]} tone="dim">
            {text}
          </T>
        </View>
      ))}
    </View>
  );
}

/** A download link: a plain <a download>, since these are files the browser saves. */
function FileLink({ href, name, children }: { href: string; name?: string; children: ReactNode }) {
  return (
    <a href={href} download={name ?? true} style={{ textDecoration: 'none', color: 'inherit', display: 'block' }}>
      {children}
    </a>
  );
}

function Files({ day, summary }: { day: string; summary: NightSummary }) {
  const { colors } = useTheme();
  const [open, setOpen] = useState<'raw' | 'state' | null>(null);
  const groups = (['raw', 'state'] as const).map((kind) => {
    const files = summary.files.filter((f) => f.kind === kind);
    return { kind, files, bytes: files.reduce((a, f) => a + f.bytes, 0) };
  });
  return (
    <DPanel
      title="Files"
      style={styles.belowPanel}
      trailing={
        <FileLink href={`/api/night/${day}`} name={`${day}.json`}>
          <Act title="Summary JSON" onPress={() => {}} />
        </FileLink>
      }
    >
      {groups.map((g, i) => (
        <View key={g.kind}>
          <Pressable
            onPress={() => setOpen(open === g.kind ? null : g.kind)}
            accessibilityRole="button"
            accessibilityState={{ expanded: open === g.kind }}
            style={[styles.fileRow, i > 0 && { borderTopWidth: StyleSheet.hairlineWidth, borderTopColor: colors.line }]}
          >
            <T style={[dtext(14), { flex: 1 }]}>
              {plural(g.files.length, `${g.kind} hour file`)}
            </T>
            <T style={[dtext(14), tabular]} tone="dim">
              {byteText(g.bytes)}
            </T>
            <Ionicons name={open === g.kind ? 'chevron-up' : 'chevron-down'} size={13} color={colors.faint} />
          </Pressable>
          {open === g.kind
            ? g.files.map((f) => (
                <FileLink key={f.name} href={f.url} name={f.name}>
                  <View style={styles.file}>
                    <T style={[dtext(12, 'regular', 16), tabular, { flex: 1 }]} tone="dim" numberOfLines={1} ellipsizeMode="middle">
                      {f.name}
                    </T>
                    <T style={[dtext(12, 'regular', 16), tabular]} tone="dim">
                      {byteText(f.bytes)}
                    </T>
                  </View>
                </FileLink>
              ))
            : null}
        </View>
      ))}
    </DPanel>
  );
}

const styles = StyleSheet.create({
  title: { flexDirection: 'row', alignItems: 'center', gap: 20 },
  steps: { flexDirection: 'row', gap: 6 },
  step: { width: 30, height: 30, borderRadius: 8, alignItems: 'center', justifyContent: 'center' },
  figs: { flexDirection: 'row', gap: 20, marginTop: 4, marginBottom: 26 },
  fig: { flex: 1, minWidth: 200, paddingVertical: 14, paddingHorizontal: 18 },
  charts: { paddingHorizontal: 24, paddingTop: 4, paddingBottom: 8 },
  source: { marginTop: -12, marginBottom: 14 },
  below: { flexDirection: 'row', gap: 20, marginTop: 20, alignItems: 'stretch' },
  belowPanel: { flex: 1, paddingBottom: 10 },
  events: { paddingTop: 12, gap: 8 },
  event: { flexDirection: 'row' },
  fileRow: { flexDirection: 'row', alignItems: 'center', gap: 10, paddingVertical: 9 },
  file: { flexDirection: 'row', gap: 10, paddingVertical: 4, paddingLeft: 12 },
});
