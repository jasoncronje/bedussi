/**
 * One measurement across a night, as MetricView.swift's Swift Chart: a
 * smooth ink line over a fading area, the average as a dashed rule, hours
 * every 2 along the bottom and values on the leading edge. Drawn by Skia
 * when the build has it; otherwise the line is drawn with plain views.
 */

import { useState, type ComponentType } from 'react';
import { StyleSheet, View, type LayoutChangeEvent } from 'react-native';

import { useTheme } from '@/design';

import { native } from '../native';
import { T } from '../Text';

export interface ChartPoint {
  t: number;
  v: number;
}

export interface PlotProps {
  width: number;
  height: number;
  /** Points in plot coordinates. */
  points: { x: number; y: number }[];
  /** The average's y, if any. */
  rule: number | null;
  ink: string;
  faint: string;
}

const SkiaPlot: ComponentType<PlotProps> | null = native.skia
  // eslint-disable-next-line @typescript-eslint/no-require-imports -- loaded only when this build has the native module
  ? (require('./MetricChartSkia') as { default: ComponentType<PlotProps> }).default
  : null;

const plotHeight = 240;
const axisWidth = 34;
const axisHeight = 20;

/** Round steps for the value axis, without zero (`.automatic(includesZero: false)`). */
function valueTicks(min: number, max: number): { lo: number; hi: number; ticks: number[] } {
  if (min === max) {
    min -= 1;
    max += 1;
  }
  const raw = (max - min) / 4;
  const power = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * power).find((s) => s >= raw) ?? raw;
  const lo = Math.floor(min / step) * step;
  const hi = Math.ceil(max / step) * step;
  const ticks: number[] = [];
  for (let v = lo; v <= hi + step / 2; v += step) ticks.push(Math.round(v * 1e6) / 1e6);
  return { lo, hi, ticks };
}

/** Every second whole hour between `from` and `to` (`.stride(by: .hour, count: 2)`). */
export function hourTicks(from: number, to: number): number[] {
  const start = new Date(from);
  start.setMinutes(0, 0, 0);
  if (start.getHours() % 2 === 1) start.setHours(start.getHours() + 1);
  const ticks: number[] = [];
  for (const d = start; d.getTime() <= to; d.setHours(d.getHours() + 2)) if (d.getTime() >= from) ticks.push(d.getTime());
  return ticks;
}

export function MetricChart({ points, average }: { points: ChartPoint[]; average: number | null }) {
  const { colors } = useTheme();
  const [width, setWidth] = useState(0);
  if (points.length === 0) return <View style={{ height: plotHeight + axisHeight }} />;

  const values = points.map((p) => p.v);
  const { lo, hi, ticks } = valueTicks(Math.min(...values, average ?? Infinity), Math.max(...values, average ?? -Infinity));
  const from = points[0]!.t;
  const to = points[points.length - 1]!.t;
  const plotWidth = Math.max(width - axisWidth, 0);
  const x = (t: number) => (to > from ? ((t - from) / (to - from)) * plotWidth : plotWidth / 2);
  const y = (v: number) => plotHeight - ((v - lo) / (hi - lo)) * plotHeight;
  const plot: PlotProps = {
    width: plotWidth,
    height: plotHeight,
    points: points.map((p) => ({ x: x(p.t), y: y(p.v) })),
    rule: average === null ? null : y(average),
    ink: colors.ink,
    faint: colors.faint,
  };

  return (
    <View onLayout={(e: LayoutChangeEvent) => setWidth(e.nativeEvent.layout.width)}>
      <View style={{ flexDirection: 'row' }}>
        <View style={{ width: axisWidth, height: plotHeight }}>
          {ticks.map((v) => (
            <T key={v} variant="caption2" tone="faint" style={[styles.yLabel, { top: y(v) - 7 }]}>
              {String(v)}
            </T>
          ))}
        </View>
        {width > 0 ? SkiaPlot ? <SkiaPlot {...plot} /> : <ViewPlot {...plot} /> : null}
      </View>
      <View style={{ marginLeft: axisWidth, height: axisHeight }}>
        {width > 0
          ? hourTicks(from, to).map((t) => (
              <T key={t} variant="caption2" tone="faint" style={[styles.xLabel, { left: x(t) }]}>
                {new Date(t).toLocaleTimeString(undefined, { hour: 'numeric' })}
              </T>
            ))
          : null}
      </View>
    </View>
  );
}

/** The line as short rotated strokes and the rule as dashes, for builds without Skia. */
function ViewPlot({ width, height, points, rule, ink, faint }: PlotProps) {
  return (
    <View style={{ width, height }}>
      {rule !== null
        ? Array.from({ length: Math.floor(width / 7) }, (_, i) => (
            <View key={`d${i}`} style={{ position: 'absolute', left: i * 7, top: rule - 0.5, width: 3, height: 1, backgroundColor: faint }} />
          ))
        : null}
      {points.slice(1).map((p, i) => {
        const a = points[i]!;
        const dx = p.x - a.x;
        const dy = p.y - a.y;
        const length = Math.hypot(dx, dy);
        return (
          <View
            key={i}
            style={{
              position: 'absolute',
              left: (a.x + p.x) / 2 - length / 2,
              top: (a.y + p.y) / 2 - 0.75,
              width: length,
              height: 1.5,
              borderRadius: 0.75,
              backgroundColor: ink,
              transform: [{ rotate: `${Math.atan2(dy, dx)}rad` }],
            }}
          />
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  yLabel: { position: 'absolute', left: 0, fontVariant: ['tabular-nums'] },
  xLabel: { position: 'absolute', top: 4 },
});
