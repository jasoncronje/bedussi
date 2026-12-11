/**
 * A night's calm charts on one shared time axis (mockup A-night): a label
 * column with the night's average, then an inline SVG plot stretched to the
 * row. Lines are 1.6 px whatever the width; marks are dashed rules. Web only
 * (DOM <svg>); the phone keeps its own Skia chart.
 */

import type { ReactNode } from 'react';
import { StyleSheet, View } from 'react-native';

import { T } from '@/components/Text';
import { useTheme } from '@/design';

import { dtext, tabular, useDesk } from './ui';

const W = 1000;

export interface Span {
  fromMs: number;
  toMs: number;
}

export type Point = [number, number | null];

const xOf = (t: number, span: Span) => ((t - span.fromMs) / (span.toMs - span.fromMs)) * W;

/** Smooth path through the points, broken where a value is missing (Catmull-Rom as cubic Béziers). */
function smoothPath(points: [number, number][][]): string {
  let d = '';
  for (const run of points) {
    if (run.length === 0) continue;
    d += `M${run[0]![0].toFixed(1)},${run[0]![1].toFixed(1)}`;
    if (run.length === 1) {
      d += `h0.5`;
      continue;
    }
    for (let i = 0; i < run.length - 1; i++) {
      const p0 = run[i - 1] ?? run[i]!;
      const p1 = run[i]!;
      const p2 = run[i + 1]!;
      const p3 = run[i + 2] ?? p2;
      const c1 = [p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6];
      const c2 = [p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6];
      d += ` C${c1[0]!.toFixed(1)},${c1[1]!.toFixed(1)} ${c2[0]!.toFixed(1)},${c2[1]!.toFixed(1)} ${p2[0].toFixed(1)},${p2[1].toFixed(1)}`;
    }
  }
  return d;
}

/** Runs of present values in plot coordinates; a gap longer than `breakMs` splits a run. */
function runs(series: Point[], span: Span, y: (v: number) => number, breakMs: number): [number, number][][] {
  const out: [number, number][][] = [];
  let run: [number, number][] = [];
  let last = -Infinity;
  for (const [t, v] of series) {
    if (t < span.fromMs || t > span.toMs) continue;
    if (v === null) continue;
    if (t - last > breakMs && run.length) {
      out.push(run);
      run = [];
    }
    run.push([xOf(t, span), y(v)]);
    last = t;
  }
  if (run.length) out.push(run);
  return out;
}

/** Thins a 30 s series to about one point per `stepMs`, averaging, so the line stays calm. */
export function thin(series: Point[], stepMs: number): Point[] {
  const out: Point[] = [];
  let bucket = -1;
  let sum = 0;
  let n = 0;
  let t0 = 0;
  const flush = () => {
    if (bucket >= 0) out.push([t0, n ? sum / n : null]);
  };
  for (const [t, v] of series) {
    const b = Math.floor(t / stepMs);
    if (b !== bucket) {
      flush();
      bucket = b;
      sum = 0;
      n = 0;
      t0 = b * stepMs + stepMs / 2;
    }
    if (v !== null) {
      sum += v;
      n += 1;
    }
  }
  flush();
  return out;
}

function Marks({ marks, span, height, color }: { marks: number[]; span: Span; height: number; color: string }) {
  return (
    <>
      {marks
        .filter((m) => m >= span.fromMs && m <= span.toMs)
        .map((m) => (
          <line key={m} x1={xOf(m, span)} x2={xOf(m, span)} y1={0} y2={height} stroke={color} strokeDasharray="3 3" vectorEffect="non-scaling-stroke" />
        ))}
    </>
  );
}

function Svg({ height, children }: { height: number; children: ReactNode }) {
  return (
    <svg viewBox={`0 0 ${W} ${height}`} height={height} width="100%" preserveAspectRatio="none" style={{ display: 'block', overflow: 'visible' }}>
      {children}
    </svg>
  );
}

/** A smooth line, scaled to its own range with a little room. */
/** `maxGapMs` breaks the line where samples are further apart; Eight Sleep's series are sparser than the hub's. */
export function LinePlot({ series, span, marks, height = 64, maxGapMs = 10 * 60_000 }: { series: Point[]; span: Span; marks: number[]; height?: number; maxGapMs?: number }) {
  const { colors } = useTheme();
  const values = series.map(([, v]) => v).filter((v): v is number => v !== null);
  if (!values.length) return <NoData height={height} />;
  let lo = Math.min(...values);
  let hi = Math.max(...values);
  const pad = Math.max((hi - lo) * 0.25, 0.5);
  lo -= pad;
  hi += pad;
  const y = (v: number) => height - ((v - lo) / (hi - lo)) * height;
  const d = smoothPath(runs(series, span, y, maxGapMs));
  return (
    <Svg height={height}>
      <Marks marks={marks} span={span} height={height} color={colors.line} />
      <path d={d} fill="none" stroke={colors.ink} strokeWidth={1.6} strokeLinejoin="round" strokeLinecap="round" vectorEffect="non-scaling-stroke" />
    </Svg>
  );
}

/** The heating level as steps around zero: cool below in blue, warm above in red, each over a faint fill. */
export function LevelPlot({ series, span, marks, limit, height = 64 }: { series: Point[]; span: Span; marks: number[]; limit: number; height?: number }) {
  const { colors } = useTheme();
  if (!series.some(([, v]) => v !== null)) return <NoData height={height} />;
  const max = Math.max(limit, ...series.map(([, v]) => Math.abs(v ?? 0)), 1);
  const y = (v: number) => height / 2 - (v / max) * (height / 2 - 2);
  const zero = y(0);
  let line = '';
  let area = '';
  let prev: number | null = null;
  let start = 0;
  for (const [t, v] of series) {
    if (t < span.fromMs || t > span.toMs) continue;
    const x = xOf(t, span);
    if (v === null) {
      if (prev !== null) {
        line += ` H${x.toFixed(1)}`;
        area += ` H${x.toFixed(1)} V${zero.toFixed(1)} H${start.toFixed(1)} Z`;
      }
      prev = null;
      continue;
    }
    if (prev === null) {
      line += ` M${x.toFixed(1)},${y(v).toFixed(1)}`;
      area += ` M${x.toFixed(1)},${zero.toFixed(1)} V${y(v).toFixed(1)}`;
      start = x;
    } else if (v !== prev) {
      line += ` H${x.toFixed(1)} V${y(v).toFixed(1)}`;
      area += ` H${x.toFixed(1)} V${y(v).toFixed(1)}`;
    }
    prev = v;
  }
  if (prev !== null) {
    const x = xOf(Math.min(series[series.length - 1]![0], span.toMs), span);
    line += ` H${x.toFixed(1)}`;
    area += ` H${x.toFixed(1)} V${zero.toFixed(1)} H${start.toFixed(1)} Z`;
  }
  return (
    <Svg height={height}>
      <defs>
        <clipPath id="warm-half">
          <rect x={0} y={-4} width={W} height={zero + 4} />
        </clipPath>
        <clipPath id="cool-half">
          <rect x={0} y={zero} width={W} height={height - zero + 4} />
        </clipPath>
      </defs>
      <Marks marks={marks} span={span} height={height} color={colors.line} />
      <line x1={0} x2={W} y1={zero} y2={zero} stroke={colors.line} vectorEffect="non-scaling-stroke" />
      <path d={area} fill={colors.warm} opacity={0.16} clipPath="url(#warm-half)" />
      <path d={area} fill={colors.cool} opacity={0.16} clipPath="url(#cool-half)" />
      <path d={line} fill="none" stroke={colors.warm} strokeWidth={1.6} vectorEffect="non-scaling-stroke" clipPath="url(#warm-half)" />
      <path d={line} fill="none" stroke={colors.cool} strokeWidth={1.6} vectorEffect="non-scaling-stroke" clipPath="url(#cool-half)" />
    </Svg>
  );
}

/**
 * Movement: one thin bar per point, as tall as the share of that time the
 * sleeper was moving (0 to 1). Still time draws nothing, so a quiet night is
 * a baseline with a few marks. The scale's top is the tallest bar, at least
 * `floor`, so a still night stays low.
 */
export function BarPlot({ series, span, marks, height = 52, floor = 0.1 }: { series: Point[]; span: Span; marks: number[]; height?: number; floor?: number }) {
  const { colors } = useTheme();
  const shown = series.filter((p): p is [number, number] => p[1] !== null && p[0] >= span.fromMs && p[0] <= span.toMs);
  if (!shown.length) return <NoData height={height} />;
  const top = Math.max(floor, ...shown.map(([, v]) => v));
  const step = shown.length > 1 ? Math.min(...shown.slice(1).map(([t], i) => t - shown[i]![0])) : 5 * 60_000;
  const w = Math.max((step / (span.toMs - span.fromMs)) * W * 0.55, 1.2);
  return (
    <Svg height={height}>
      <Marks marks={marks} span={span} height={height} color={colors.line} />
      <line x1={0} x2={W} y1={height - 0.5} y2={height - 0.5} stroke={colors.line} vectorEffect="non-scaling-stroke" />
      {shown
        .filter(([, v]) => v > 0)
        .map(([t, v]) => {
          const h = Math.max((v / top) * (height - 2), 1.5);
          return <rect key={t} x={xOf(t, span) - w / 2} y={height - h} width={w} height={h} rx={Math.min(w / 2, 1.5)} fill={colors.ink} opacity={0.35 + 0.65 * Math.min(v / top, 1)} />;
        })}
    </Svg>
  );
}

/** Time in bed as a lane: one rounded bar per stretch. `empty` says what no stretches means, when it isn't missing data. */
export function LanePlot({ stretches, span, height = 24, empty }: { stretches: [number, number][]; span: Span; height?: number; empty?: string }) {
  const { colors } = useTheme();
  if (!stretches.length) return <NoData height={height} text={empty} />;
  return (
    <Svg height={height}>
      {stretches.map(([a, b]) => {
        const x0 = Math.max(xOf(a, span), 0);
        const x1 = Math.min(xOf(b, span), W);
        return <rect key={a} x={x0} y={height / 2 - 2.5} width={Math.max(x1 - x0, 1)} height={5} rx={2.5} fill={colors.ink} />;
      })}
    </Svg>
  );
}

/**
 * The Night stage on two tracks to compare: the top one from when the hub
 * would have switched to Night and Dawn had it followed sleep (the accent violet), the
 * bottom one from when the clock schedule did (ink). Each is a bar from
 * Night to Dawn with an upright tick at both; a Night with no Dawn runs,
 * fainter, to `openToMs`. The row's label says which track is which.
 */
export interface StageTrack {
  nightMs: number | null;
  dawnMs: number | null;
}

export function StagePlot({ bySleep, byClock, span, openToMs, height = 40 }: { bySleep: StageTrack; byClock: StageTrack; span: Span; openToMs: number; height?: number }) {
  const { colors } = useTheme();
  const tracks: [StageTrack, string, number][] = [
    [bySleep, colors.accent, height / 2 - 8],
    [byClock, colors.ink, height / 2 + 8],
  ];
  const inSpan = (t: number | null): t is number => t !== null && t >= span.fromMs && t <= span.toMs;
  return (
    <Svg height={height}>
      {tracks.map(([track, color, y], i) => {
        const from = track.nightMs;
        const to = track.dawnMs ?? (from !== null && openToMs > from ? openToMs : null);
        const x0 = from === null ? null : Math.min(Math.max(xOf(from, span), 0), W);
        const x1 = to === null ? null : Math.min(Math.max(xOf(to, span), 0), W);
        return (
          <g key={i}>
            {x0 !== null && x1 !== null && x1 > x0 ? (
              <rect x={x0} y={y - 2.5} width={x1 - x0} height={5} rx={2.5} fill={color} opacity={track.dawnMs === null ? 0.55 : 1} />
            ) : null}
            {[track.nightMs, track.dawnMs].filter(inSpan).map((t) => (
              <line key={t} x1={xOf(t, span)} x2={xOf(t, span)} y1={y - 6} y2={y + 6} stroke={color} strokeWidth={2} strokeLinecap="round" vectorEffect="non-scaling-stroke" />
            ))}
          </g>
        );
      })}
    </Svg>
  );
}

/** One line of a stage row's label: the track's colour, its name, its times. */
export function StageKey({ color, name, value }: { color: string; name: string; value: string | null }) {
  const desk = useDesk();
  return (
    <View style={styles.key}>
      <View style={[styles.swatch, { backgroundColor: color }]} />
      <T style={dtext(12, 'regular', 16)} color={desk.off}>
        {name}
      </T>
      <T style={[dtext(12, 'semibold', 16), tabular]} color={value ? desk.colors.ink : desk.off}>
        {value ?? 'None'}
      </T>
    </View>
  );
}

function NoData({ height, text = 'No data' }: { height: number; text?: string }) {
  const desk = useDesk();
  return (
    <View style={{ height, justifyContent: 'center' }}>
      {text === 'No data' ? (
        <T style={dtext(13)} tone="faint">
          {text}
        </T>
      ) : (
        <T style={dtext(13)} color={desk.off}>
          {text}
        </T>
      )}
    </View>
  );
}

/**
 * One chart row: the name and its figure on the left, the plot on the right.
 * `note` is a second line under the figure; `legend` stands in for the figure.
 */
export function ChartRow({
  title,
  value,
  note,
  legend,
  first,
  children,
}: {
  title: string;
  value: string | null;
  note?: string | null;
  legend?: ReactNode;
  first?: boolean;
  children: ReactNode;
}) {
  const { colors } = useTheme();
  const desk = useDesk();
  return (
    <View style={[styles.row, !first && { borderTopWidth: StyleSheet.hairlineWidth, borderTopColor: colors.line }]}>
      <View style={styles.label}>
        <T style={dtext(14, 'semibold', 20)}>{title}</T>
        {legend ?? (
          <T style={[dtext(13, 'semibold', 18), tabular, { marginTop: 4 }]} tone={value ? 'ink' : 'faint'}>
            {value ?? '–'}
          </T>
        )}
        {note ? (
          <T style={[dtext(12, 'regular', 16), tabular, { marginTop: 2 }]} color={desk.off}>
            {note}
          </T>
        ) : null}
      </View>
      <View style={styles.plot}>{children}</View>
    </View>
  );
}

/** Hours along the bottom, every two, under the plots. */
export function TimeAxis({ span }: { span: Span }) {
  const ticks: number[] = [];
  const d = new Date(span.fromMs);
  d.setMinutes(0, 0, 0);
  if (d.getTime() < span.fromMs) d.setHours(d.getHours() + 1);
  if (d.getHours() % 2) d.setHours(d.getHours() + 1);
  for (; d.getTime() <= span.toMs; d.setHours(d.getHours() + 2)) ticks.push(d.getTime());
  return (
    <View style={styles.axisRow}>
      <View style={styles.label} />
      <View style={[styles.plot, { height: 16 }]}>
        {ticks.map((t) => {
          const share = (t - span.fromMs) / (span.toMs - span.fromMs);
          const shift = share < 0.03 ? '0%' : share > 0.97 ? '-100%' : '-50%';
          return (
            <T
              key={t}
              style={[dtext(12, 'regular', 16), tabular, { position: 'absolute', left: `${share * 100}%`, transform: [{ translateX: shift as unknown as number }] }]}
              tone="dim"
            >
              {new Date(t).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })}
            </T>
          );
        })}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: 20, paddingVertical: 14 },
  label: { width: 200 },
  plot: { flex: 1, minWidth: 0 },
  axisRow: { flexDirection: 'row', gap: 20, paddingTop: 8, paddingBottom: 6 },
  key: { flexDirection: 'row', alignItems: 'center', gap: 6, marginTop: 4 },
  swatch: { width: 10, height: 5, borderRadius: 2.5 },
});
