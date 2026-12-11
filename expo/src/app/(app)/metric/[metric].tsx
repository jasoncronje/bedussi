/**
 * One measurement across one night (MetricView.swift). Params: `metric`, and
 * `night`: the session id, or `es-<day>` for a night imported from Eight Sleep.
 */

import type { SessionReply } from '@bedussi/hub-client';
import { useLocalSearchParams } from 'expo-router';
import { useEffect, useState } from 'react';
import { ActivityIndicator } from 'react-native';

import { Panel } from '@/components/Glass';
import { Screen } from '@/components/Screen';
import { importedAverage, importedSeries, useImportedNights } from '@/components/sleep/imported';
import { MetricChart, type ChartPoint } from '@/components/sleep/MetricChart';
import { metricNames, metrics, metricStat, metricText, pointValue, shareText, type Metric } from '@/components/sleep/metrics';
import { MovementChart } from '@/components/sleep/MovementChart';
import { Caps, T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { moods, numeral, useTheme } from '@/design';
import { useHub } from '@/hub/context';

export default function MetricScreen() {
  const { colors } = useTheme();
  const { client } = useHub();
  const params = useLocalSearchParams<{ metric: string; night: string }>();
  const metric = metrics.find((m) => m === params.metric) ?? null;
  const { profile } = useBed();
  const importedDay = params.night?.startsWith('es-') ? params.night.slice(3) : null;
  const imports = useImportedNights(importedDay ? profile?.id : null);
  const id = importedDay ? NaN : Number(params.night);
  const [reply, setReply] = useState<SessionReply | null | undefined>(undefined);

  useEffect(() => {
    if (!client || !Number.isFinite(id)) return;
    let live = true;
    client
      .session(id)
      .then((r) => live && setReply(r))
      .catch(() => live && setReply(null));
    return () => {
      live = false;
    };
  }, [client, id]);

  const shown = !client || !Number.isFinite(id) ? null : reply;
  const title = metric ? metricNames[metric] : '';

  if (importedDay) {
    const night = imports.nights.find((n) => n.day === importedDay) ?? null;
    return (
      <Screen title={title} mood={moods.night}>
        {night && metric ? (
          <Figures
            metric={metric}
            average={importedAverage(night, metric)}
            points={importedSeries(night, metric).map(([t, v]) => ({ t, v }))}
            note="From Eight Sleep"
          />
        ) : imports.loading ? (
          <ActivityIndicator color={colors.dim} style={{ marginTop: 120 }} />
        ) : (
          <T tone="dim" style={{ marginTop: 120, textAlign: 'center' }}>
            That night is no longer here
          </T>
        )}
      </Screen>
    );
  }

  return (
    <Screen title={title} mood={moods.night}>
      {shown === undefined ? (
        <ActivityIndicator color={colors.dim} style={{ marginTop: 120 }} />
      ) : shown && metric ? (
        <Night metric={metric} reply={shown} />
      ) : (
        <T tone="dim" style={{ marginTop: 120, textAlign: 'center' }}>
          That night is no longer here
        </T>
      )}
    </Screen>
  );
}

function Night({ metric, reply }: { metric: Metric; reply: SessionReply }) {
  const average = metricStat(metric, reply.session)?.avg ?? null;
  const who = reply.session.who;
  // One value per window: a whole-bed night has a point per side in each
  // window, so take their mean rather than zigzag between the two.
  const windows = new Map<number, { sum: number; n: number }>();
  for (const p of reply.points) {
    if (who !== 'bed' && p.side !== who) continue;
    const v = pointValue(metric, p);
    if (v === null) continue;
    const w = windows.get(p.startMs) ?? { sum: 0, n: 0 };
    windows.set(p.startMs, { sum: w.sum + v, n: w.n + 1 });
  }
  const points: ChartPoint[] = [...windows].map(([t, w]) => ({ t, v: w.sum / w.n }));
  points.sort((a, b) => a.t - b.t);
  if (metric === 'movement') return <Movement points={points} />;
  return <Figures metric={metric} average={average} points={points} note={metric === 'hrv' ? 'Experimental' : null} />;
}

/** The share of the time in bed spent moving, and where in the night it was. */
function Movement({ points }: { points: ChartPoint[] }) {
  const share = points.length ? points.reduce((a, p) => a + p.v, 0) / points.length : null;
  return (
    <>
      <Caps style={{ marginTop: 32, textAlign: 'center' }}>Moving</Caps>
      <T style={[numeral(56), { textAlign: 'center' }]}>{share === null ? '–' : shareText(share)}</T>
      <T variant="subheadline" tone="dim" style={{ textAlign: 'center', marginBottom: 32 }}>
        {share === null ? ' ' : 'of the time in bed'}
      </T>
      <Panel style={{ paddingVertical: 8 + 12 }}>
        <MovementChart points={points} />
      </Panel>
      <T variant="subheadline" tone="dim" style={{ marginTop: 24 }}>
        {share === null
          ? 'No movement for this night. The hub measures it from version 2026-12-11 on.'
          : 'Each bar is a few minutes: the taller, the more of them you spent moving.'}
      </T>
    </>
  );
}

function Figures({ metric, average, points, note }: { metric: Metric; average: number | null; points: ChartPoint[]; note: string | null }) {
  return (
    <>
      <Caps style={{ marginTop: 32, textAlign: 'center' }}>Average</Caps>
      <T style={[numeral(56), { textAlign: 'center', marginBottom: 32 }]}>{average === null ? '–' : metricText(metric, average)}</T>
      <Panel style={{ paddingVertical: 8 + 12 }}>
        <MetricChart points={points} average={average} />
      </Panel>
      {note ? (
        <T variant="subheadline" tone="dim" style={{ marginTop: 24 }}>
          {note}
        </T>
      ) : null}
    </>
  );
}
