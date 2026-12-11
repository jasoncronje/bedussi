/**
 * Recording: what the logger next to the hub is doing (logger/dashboard.py
 * status): recording or not, the streams, data rates, disk, its daily jobs
 * and the last gaps, then each night: how much of it was recorded, its gaps
 * and its size on disk. Refreshes every 10 s while shown (the nights every
 * 2 min).
 */

import { StyleSheet, View } from 'react-native';

import { Glass } from '@/components/Glass';
import { Screen } from '@/components/Screen';
import { T } from '@/components/Text';
import { ageText, byteText, nightTitle, useLogger, type LoggerStatus, type NightHead } from '@/web/loggerApi';

import { DesktopPage } from './DesktopPage';
import { DCaps, Dot, DPanel, DRow, dtext, Empty, Loading, tabular } from './ui';
import { useDesktop } from './useDesktop';

const pct = (r: number | null | undefined) => (r === null || r === undefined ? null : `${(r * 100).toFixed(r >= 0.999 && r < 1 ? 2 : 1)}%`);

const stamp = (ms: number) =>
  new Date(ms).toLocaleString(undefined, { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });

function Fig({ label, value, sub, bad }: { label: string; value: string; sub?: string | null; bad?: boolean }) {
  return (
    <Glass style={styles.fig}>
      <DCaps>{label}</DCaps>
      <T style={[dtext(32, 'semibold', 40), tabular, { letterSpacing: -0.8, marginTop: 6 }]} tone={bad ? 'warm' : 'ink'} numberOfLines={1}>
        {value}
      </T>
      <T style={[dtext(13, 'regular', 18), tabular]} tone="dim" numberOfLines={1}>
        {sub || ' '}
      </T>
    </Glass>
  );
}

export function RecordingPage() {
  const desktop = useDesktop();
  const { data: s, error } = useLogger<LoggerStatus>('/api/status', 10_000);
  const content = !s ? (
    error ? (
      <Empty>{`The logger didn't answer: ${error}`}</Empty>
    ) : (
      <Loading />
    )
  ) : (
    <Status s={s} wide={desktop} />
  );
  const title = !s ? 'Recording' : s.recording ? 'Recording' : 'Not recording';
  if (!desktop) return <Screen title={title}>{content}</Screen>;
  return (
    <DesktopPage
      title={
        <View style={styles.state}>
          {s ? <Dot ok={s.recording} size={10} /> : null}
          <T style={[dtext(28, 'semibold', 34), { letterSpacing: -0.4 }]} accessibilityRole="header">
            {title}
          </T>
        </View>
      }
      meta={s?.revision ? `Revision ${s.revision}` : undefined}
    >
      {content}
    </DesktopPage>
  );
}

function Status({ s, wide }: { s: LoggerStatus; wide: boolean }) {
  const h = s.health ?? {};
  const eventsOk = !!h.eventsConnected && h.eventsLineAgeSeconds != null && h.eventsLineAgeSeconds <= (h.staleAfterSeconds ?? 120);
  const ha = h.hubArchive ?? {};
  const es = h.eightSleep ?? {};
  const gaps = [...(s.recentGaps ?? [])].reverse();
  const lowDisk = h.freeBytes !== undefined && h.minFreeBytes !== undefined && h.freeBytes < h.minFreeBytes;
  return (
    <>
      {h.problems?.length ? (
        <T style={[dtext(15, 'medium', 20), { marginBottom: 16 }]} tone="warm">
          {h.problems.join(', ')}
        </T>
      ) : null}
      <View style={[styles.figs, !wide && { flexDirection: 'column' }]}>
        <Fig
          label="Last record"
          value={ageText(h.lastRecordAgeSeconds)}
          sub={h.rawConnected ? 'Raw feed connected' : 'Raw feed disconnected'}
          bad={!h.rawConnected}
        />
        <Fig label="Events stream" value={eventsOk ? 'OK' : 'Stale'} sub={`Last line ${ageText(h.eventsLineAgeSeconds)} ago`} bad={!eventsOk} />
        <Fig label="Last hour" value={`${s.rawMBLastHour} MB`} sub={`Today ${s.rawMBPerHourToday === null ? '–' : `${s.rawMBPerHourToday} MB/h`}`} />
        <Fig label="Today" value={`${Math.round(s.rawMBToday)} MB`} sub={`${s.rawFiles} raw files · ${byteText(s.rawBytesTotal)}`} />
        <Fig label="Free disk" value={byteText(h.freeBytes)} sub={`Alert under ${byteText(h.minFreeBytes)}`} bad={lowDisk} />
        <Fig label="Uptime" value={ageText(h.uptimeSeconds)} sub={`${h.gapsSinceStart ?? '–'} gaps since start`} />
      </View>
      <View style={[styles.below, !wide && { flexDirection: 'column' }]}>
        <DPanel title="Daily jobs" style={{ flex: 1 }}>
          <DRow first title="Hub archive" subtitle={`Last metrics day ${s.lastMetricsDay ?? 'none'}`} trailing={<Value bad={!!ha.lastError} text={ha.lastError ?? 'OK'} />} />
          <DRow title="Sessions checked" trailing={<Value text={ha.sessions ? stamp(ha.sessions * 1000) : 'Not yet'} />} />
          <DRow
            title="Eight Sleep pull"
            subtitle={`Newest night ${s.lastEightSleepDay ?? 'none'}${es.lastPull ? ` · last pull ${es.lastPull}` : ''}`}
            trailing={<Value bad={!!es.lastError} text={!es.enabled ? 'Off (no login)' : (es.lastError ?? 'OK')} dim={!es.enabled} />}
          />
        </DPanel>
        <DPanel title="Recent gaps" style={{ flex: 1 }}>
          {gaps.length ? (
            gaps.map((g, i) => <DRow key={`${g.ms}${i}`} first={i === 0} title={g.text} subtitle={stamp(g.ms)} />)
          ) : (
            <Empty>None</Empty>
          )}
          {h.lastError ? (
            <T style={[dtext(12, 'regular', 16), { paddingVertical: 8 }]} tone="dim">
              Last stream error: {h.lastError}
            </T>
          ) : null}
        </DPanel>
      </View>
      <RecordedNights wide={wide} />
    </>
  );
}

/** Each night the logger holds, newest first: share recorded, gaps, size (were on the Nights page). */
function RecordedNights({ wide }: { wide: boolean }) {
  const { data } = useLogger<{ nights: NightHead[] }>('/api/nights', 120_000);
  const nights = [...(data?.nights ?? [])].sort((a, b) => b.night.localeCompare(a.night));
  if (!nights.length) return null;
  return (
    <DPanel title="Nights" style={{ marginTop: wide ? 24 : 20 }}>
      {nights.map((n, i) => {
        const recorded = n.pending ? 'Working it out…' : pct(n.coverage?.ratio);
        const gaps = n.gapCount ? `${n.gapCount} ${n.gapCount === 1 ? 'gap' : 'gaps'}` : n.pending ? null : 'No gaps';
        return (
          <DRow
            key={n.night}
            first={i === 0}
            title={nightTitle(n.night)}
            subtitle={gaps}
            trailing={
              <View style={styles.nightValues}>
                <Value text={recorded ?? 'Not recorded'} dim={!recorded} />
                <View style={styles.size}>
                  <Value text={byteText(n.rawBytes)} dim />
                </View>
              </View>
            }
          />
        );
      })}
    </DPanel>
  );
}

function Value({ text, bad, dim }: { text: string; bad?: boolean; dim?: boolean }) {
  return (
    <T style={[dtext(14, 'medium', 20), tabular, { maxWidth: 280, textAlign: 'right' }]} tone={bad ? 'warm' : dim ? 'dim' : 'ink'} numberOfLines={2}>
      {text}
    </T>
  );
}

const styles = StyleSheet.create({
  state: { flexDirection: 'row', alignItems: 'center', gap: 12 },
  figs: { flexDirection: 'row', flexWrap: 'wrap', gap: 20 },
  fig: { flexBasis: '30%', flexGrow: 1, paddingVertical: 14, paddingHorizontal: 18 },
  nightValues: { flexDirection: 'row', alignItems: 'center', gap: 24 },
  size: { width: 90, alignItems: 'flex-end' },
  below: { flexDirection: 'row', gap: 20, marginTop: 24, alignItems: 'flex-start' },
});
