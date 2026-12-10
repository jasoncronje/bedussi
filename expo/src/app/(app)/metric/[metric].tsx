/** One measurement across one night (MetricView.swift). Params: `metric`, and `night`, the session id. */

import type { SessionReply } from '@bedussi/hub-client';
import { useLocalSearchParams } from 'expo-router';
import { useEffect, useState } from 'react';
import { ActivityIndicator } from 'react-native';

import { Panel } from '@/components/Glass';
import { Screen } from '@/components/Screen';
import { MetricChart, type ChartPoint } from '@/components/sleep/MetricChart';
import { metricNames, metrics, metricStat, metricText, pointValue, type Metric } from '@/components/sleep/metrics';
import { Caps, T } from '@/components/Text';
import { moods, numeral, useTheme } from '@/design';
import { useHub } from '@/hub/context';

export default function MetricScreen() {
  const { colors } = useTheme();
  const { client } = useHub();
  const params = useLocalSearchParams<{ metric: string; night: string }>();
  const metric = metrics.find((m) => m === params.metric) ?? null;
  const id = Number(params.night);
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
  const points: ChartPoint[] = [];
  for (const p of reply.points) {
    if (who !== 'bed' && p.side !== who) continue;
    const v = pointValue(metric, p);
    if (v !== null) points.push({ t: p.startMs, v });
  }
  points.sort((a, b) => a.t - b.t);
  return (
    <>
      <Caps style={{ marginTop: 32, textAlign: 'center' }}>Average</Caps>
      <T style={[numeral(56), { textAlign: 'center', marginBottom: 32 }]}>{average === null ? '–' : metricText(metric, average)}</T>
      <Panel style={{ paddingVertical: 8 + 12 }}>
        <MetricChart points={points} average={average} />
      </Panel>
      {metric === 'hrv' ? (
        <T variant="subheadline" tone="dim" style={{ marginTop: 24 }}>
          Experimental
        </T>
      ) : null}
    </>
  );
}
