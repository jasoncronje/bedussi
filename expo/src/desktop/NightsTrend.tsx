/**
 * The Nights page's trend: time in bed and heart rate over the listed
 * nights, oldest on the left, as two small charts side by side (two
 * measures, two scales, so never one chart with two axes). Bedussi's own
 * nights are the night's violet; nights imported from Eight Sleep wear the
 * same violet hatched (bars) or hollow (dots), named in the legend. Hovering
 * a night shows its numbers in the heading; clicking it opens the night.
 * The table under it is the same data as text. Web only (DOM <svg>).
 */

import { router } from 'expo-router';
import { useState } from 'react';
import { StyleSheet, View } from 'react-native';

import { Glass } from '@/components/Glass';
import { T } from '@/components/Text';
import { useTheme } from '@/design';
import { hoursText, nightTitle } from '@/web/loggerApi';

import { DCaps, dtext, tabular } from './ui';

export interface TrendNight {
  day: string;
  inBedMs: number | null;
  hr: number | null;
  eightSleep: boolean;
}

const plotHeight = 120;
/** Room above the plot for a dot or a bar's cap, and below for the baseline. */
const pad = { top: 6, bottom: 2 };

const shortDay = (day: string) => {
  const d = new Date(`${day}T12:00:00`);
  return d.toLocaleDateString(undefined, { day: 'numeric', month: 'short' });
};

const mean = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null);

export function NightsTrend({ nights }: { nights: TrendNight[] }) {
  const [hover, setHover] = useState<number | null>(null);
  const [width, setWidth] = useState(0);
  if (nights.length < 2) return null;
  const shown = hover === null ? null : nights[hover]!;
  const beds = nights.map((n) => n.inBedMs).filter((v): v is number => v !== null);
  const hrs = nights.map((n) => n.hr).filter((v): v is number => v !== null);
  const anyImported = nights.some((n) => n.eightSleep);
  const range = `${shortDay(nights[0]!.day)} to ${shortDay(nights[nights.length - 1]!.day)}`;
  const bedAvg = mean(beds);
  const hrAvg = mean(hrs);
  const plotWidth = width > 0 ? (width - 32) / 2 : 0;
  return (
    <Glass style={styles.panel}>
      <View style={styles.head}>
        <View style={styles.half}>
          <Figure
            label="Time in bed"
            value={shown ? (shown.inBedMs === null ? '–' : hoursText(shown.inBedMs)) : bedAvg === null ? '–' : hoursText(bedAvg)}
            sub={shown ? nightLine(shown) : `average · ${nights.length} nights`}
          />
        </View>
        <View style={styles.half}>
          <Figure
            label="Heart rate"
            value={shown ? (shown.hr === null ? '–' : `${Math.round(shown.hr)} bpm`) : hrAvg === null ? '–' : `${Math.round(hrAvg)} bpm`}
            sub={shown ? nightLine(shown) : 'average while in bed'}
          />
        </View>
      </View>
      <View style={styles.plots} onLayout={(e) => setWidth(e.nativeEvent.layout.width)}>
        {plotWidth > 0 ? (
          <>
            <View style={styles.half}>
              <BedBars nights={nights} width={plotWidth} hover={hover} setHover={setHover} />
            </View>
            <View style={styles.half}>
              <HeartDots nights={nights} width={plotWidth} hover={hover} setHover={setHover} />
            </View>
          </>
        ) : null}
      </View>
      <View style={styles.foot}>
        <T style={[dtext(12, 'regular', 16), tabular]} tone="dim">
          {range}
        </T>
        <View style={{ flex: 1 }} />
        {anyImported ? <Legend /> : null}
      </View>
    </Glass>
  );
}

const nightLine = (n: TrendNight) => `${nightTitle(n.day)}${n.eightSleep ? ' · Eight Sleep' : ''}`;

function Figure({ label, value, sub }: { label: string; value: string; sub: string }) {
  return (
    <View style={{ gap: 2 }}>
      <DCaps>{label}</DCaps>
      <T style={[dtext(24, 'semibold', 30), tabular, { letterSpacing: -0.4 }]}>{value}</T>
      <T style={[dtext(12, 'regular', 16), tabular]} tone="dim" numberOfLines={1}>
        {sub}
      </T>
    </View>
  );
}

/** The night's violet, and its hatch for Eight Sleep's nights (one pattern per scheme, ids kept apart). */
function useMarks() {
  const { colors, scheme } = useTheme();
  const surface = colors.background;
  return { color: colors.night, surface, grid: colors.line, hatchId: `nights-hatch-${scheme}`, scheme };
}

function Hatch({ id, color }: { id: string; color: string }) {
  return (
    <defs>
      <pattern id={id} patternUnits="userSpaceOnUse" width={5} height={5} patternTransform="rotate(45)">
        <rect width={5} height={5} fill={color} opacity={0.22} />
        <line x1={0} y1={0} x2={0} y2={5} stroke={color} strokeWidth={2.2} />
      </pattern>
    </defs>
  );
}

/** The axis labels' column, left of the marks. */
const axisWidth = 30;

/** Where night i's column sits (right of the axis labels), and how wide a mark in it may be. */
function columns(count: number, width: number) {
  const step = (width - axisWidth) / count;
  const bar = Math.max(3, Math.min(18, step - 3));
  return { step, bar, x: (i: number) => axisWidth + step * i + step / 2, left: (i: number) => axisWidth + step * i };
}

function Grid({ width, lines, color }: { width: number; lines: number[]; color: string }) {
  return (
    <>
      {lines.map((y) => (
        <line key={y} x1={axisWidth} x2={width} y1={y} y2={y} stroke={color} strokeWidth={1} shapeRendering="crispEdges" />
      ))}
    </>
  );
}

/** Hit columns over the whole plot height, wider than the marks. */
function Hits({
  nights,
  width,
  setHover,
}: {
  nights: TrendNight[];
  width: number;
  setHover: (i: number | null) => void;
}) {
  const { step, left } = columns(nights.length, width);
  return (
    <>
      {nights.map((n, i) => (
        <rect
          key={n.day}
          x={left(i)}
          y={0}
          width={step}
          height={plotHeight}
          fill="transparent"
          style={{ cursor: 'pointer' }}
          onMouseEnter={() => setHover(i)}
          onMouseLeave={() => setHover(null)}
          onClick={() => router.push({ pathname: '/nights/[day]', params: { day: n.day } })}
        >
          <title>{nightTitle(n.day)}</title>
        </rect>
      ))}
    </>
  );
}

/** Time in bed: a column a night from 0 h, gridlines at 4 and 8 h. */
function BedBars({ nights, width, hover, setHover }: { nights: TrendNight[]; width: number; hover: number | null; setHover: (i: number | null) => void }) {
  const m = useMarks();
  const { colors } = useTheme();
  const top = Math.max(10, ...nights.map((n) => (n.inBedMs ?? 0) / 3_600_000));
  const y = (h: number) => pad.top + (1 - h / top) * (plotHeight - pad.top - pad.bottom);
  const { bar, x } = columns(nights.length, width);
  const r = Math.min(4, bar / 2);
  return (
    <View>
      <svg width={width} height={plotHeight} style={{ display: 'block', overflow: 'visible' }} role="img" aria-label="Time in bed per night">
        <Hatch id={m.hatchId} color={m.color} />
        <Grid width={width} lines={[y(4), y(8)]} color={m.grid} />
        {nights.map((n, i) => {
          if (n.inBedMs === null) return null;
          const h = n.inBedMs / 3_600_000;
          const x0 = x(i) - bar / 2;
          const yTop = y(h);
          const yBase = y(0);
          // A 4 px rounded cap, square at the baseline.
          const d = `M${x0},${yBase} V${yTop + r} Q${x0},${yTop} ${x0 + r},${yTop} H${x0 + bar - r} Q${x0 + bar},${yTop} ${x0 + bar},${yTop + r} V${yBase} Z`;
          return <path key={n.day} d={d} fill={n.eightSleep ? `url(#${m.hatchId})` : m.color} opacity={hover === null || hover === i ? 1 : 0.45} />;
        })}
        <line x1={axisWidth} x2={width} y1={y(0)} y2={y(0)} stroke={colors.faint} strokeWidth={1} shapeRendering="crispEdges" />
        <Hits nights={nights} width={width} setHover={setHover} />
      </svg>
      <AxisLabel y={y(8)} text="8 h" />
      <AxisLabel y={y(4)} text="4 h" />
    </View>
  );
}

/** Heart rate: a dot a night joined by a 2 px line, scaled to the nights' own range. */
function HeartDots({ nights, width, hover, setHover }: { nights: TrendNight[]; width: number; hover: number | null; setHover: (i: number | null) => void }) {
  const m = useMarks();
  const vals = nights.map((n) => n.hr).filter((v): v is number => v !== null);
  if (!vals.length) return <View style={{ height: plotHeight }} />;
  const lo = Math.floor((Math.min(...vals) - 4) / 5) * 5;
  const hi = Math.ceil((Math.max(...vals) + 4) / 5) * 5;
  const y = (v: number) => pad.top + 4 + (1 - (v - lo) / (hi - lo)) * (plotHeight - pad.top - pad.bottom - 8);
  const { x } = columns(nights.length, width);
  const mid = Math.round((lo + hi) / 2 / 5) * 5;
  let d = '';
  let pen = false;
  nights.forEach((n, i) => {
    if (n.hr === null) {
      pen = false;
      return;
    }
    d += `${pen ? 'L' : 'M'}${x(i).toFixed(1)},${y(n.hr).toFixed(1)} `;
    pen = true;
  });
  return (
    <View>
      <svg width={width} height={plotHeight} style={{ display: 'block', overflow: 'visible' }} role="img" aria-label="Heart rate per night">
        <Grid width={width} lines={[y(hi - 5), y(mid), y(lo + 5)].filter((v, i, a) => a.indexOf(v) === i)} color={m.grid} />
        <path d={d} fill="none" stroke={m.color} strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" opacity={0.5} />
        {nights.map((n, i) =>
          n.hr === null ? null : (
            <circle
              key={n.day}
              cx={x(i)}
              cy={y(n.hr)}
              r={hover === i ? 5.5 : 4}
              fill={n.eightSleep ? m.surface : m.color}
              stroke={n.eightSleep ? m.color : m.surface}
              strokeWidth={2}
            />
          ),
        )}
        <Hits nights={nights} width={width} setHover={setHover} />
      </svg>
      <AxisLabel y={y(hi - 5)} text={String(hi - 5)} />
      <AxisLabel y={y(lo + 5)} text={String(lo + 5)} />
    </View>
  );
}

function AxisLabel({ y, text }: { y: number; text: string }) {
  return (
    <T pointerEvents="none" style={[dtext(11, 'regular', 14), tabular, styles.axis, { top: y - 7 }]} tone="dim">
      {text}
    </T>
  );
}

function Legend() {
  const m = useMarks();
  return (
    <View style={styles.legend}>
      <View style={styles.key}>
        <View style={[styles.swatch, { backgroundColor: m.color }]} />
        <T style={dtext(12, 'regular', 16)} tone="dim">
          Bedussi
        </T>
      </View>
      <View style={styles.key}>
        <svg width={10} height={10} aria-hidden="true">
          <Hatch id={`${m.hatchId}-key`} color={m.color} />
          <rect width={10} height={10} rx={2} fill={`url(#${m.hatchId}-key)`} />
        </svg>
        <T style={dtext(12, 'regular', 16)} tone="dim">
          Eight Sleep, imported
        </T>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  panel: { paddingHorizontal: 20, paddingTop: 16, paddingBottom: 12, marginBottom: 20 },
  head: { flexDirection: 'row', gap: 32, marginBottom: 14 },
  plots: { flexDirection: 'row', gap: 32 },
  half: { flex: 1, minWidth: 0 },
  foot: { flexDirection: 'row', alignItems: 'center', marginTop: 10 },
  legend: { flexDirection: 'row', gap: 16 },
  key: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  swatch: { width: 10, height: 10, borderRadius: 2 },
  axis: { position: 'absolute', left: 0, width: axisWidth - 8, textAlign: 'right' },
});
