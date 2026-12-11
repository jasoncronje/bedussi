/**
 * Movement across a night: one thin bar per few minutes, as tall as the
 * share of that time the sleeper was moving. Still stretches stay empty, so
 * a quiet night reads as a quiet line with a few marks on it. Same frame as
 * MetricChart (values on the leading edge, hours every 2 along the bottom).
 * Plain views, so it draws the same with or without Skia.
 */

import { useState } from "react";
import { StyleSheet, View, type LayoutChangeEvent } from "react-native";

import { useTheme } from "@/design";

import { T } from "../Text";
import { hourTicks, type ChartPoint } from "./MetricChart";

const plotHeight = 240;
const axisWidth = 34;
const axisHeight = 20;
/** Bars this far apart on screen, at least: wider nights get longer bins. */
const pitch = 5;
const minuteSteps = [5, 10, 15, 20, 30];

export interface MovementBin {
  t: number;
  /** Mean share of the bin's time spent moving, 0 to 1. */
  share: number;
}

/** Means over `stepMs` bins from the first point's bin to the last. */
export function movementBins(
  points: ChartPoint[],
  stepMs: number,
): MovementBin[] {
  const sums = new Map<number, { sum: number; n: number }>();
  for (const p of points) {
    const b = Math.floor(p.t / stepMs);
    const s = sums.get(b) ?? { sum: 0, n: 0 };
    sums.set(b, { sum: s.sum + p.v, n: s.n + 1 });
  }
  return [...sums]
    .sort((a, b) => a[0] - b[0])
    .map(([b, s]) => ({ t: b * stepMs + stepMs / 2, share: s.sum / s.n }));
}

/** The top of the value axis: the tallest bar rounded up, never under 10 % so a still night stays low. */
export function movementTop(bins: MovementBin[]): number {
  const peak = Math.max(0, ...bins.map((b) => b.share));
  return [0.1, 0.2, 0.3, 0.5, 0.75, 1].find((v) => v >= peak) ?? 1;
}

export function MovementChart({ points }: { points: ChartPoint[] }) {
  const { colors } = useTheme();
  const [width, setWidth] = useState(0);
  if (points.length === 0)
    return <View style={{ height: plotHeight + axisHeight }} />;

  const from = points[0]!.t;
  const to = points[points.length - 1]!.t;
  const plotWidth = Math.max(width - axisWidth, 0);
  const minutes =
    minuteSteps.find(
      (m) => plotWidth > 0 && (to - from) / (m * 60_000) <= plotWidth / pitch,
    ) ?? 30;
  const bins = movementBins(points, minutes * 60_000);
  const top = movementTop(bins);
  const x = (t: number) =>
    to > from ? ((t - from) / (to - from)) * plotWidth : plotWidth / 2;
  const y = (v: number) => plotHeight - (v / top) * plotHeight;
  const ticks = [0, top / 2, top];
  const barWidth = Math.max(
    Math.min(
      (plotWidth / Math.max((to - from) / (minutes * 60_000), 1)) * 0.6,
      6,
    ),
    2,
  );

  return (
    <View
      onLayout={(e: LayoutChangeEvent) => setWidth(e.nativeEvent.layout.width)}
    >
      <View style={{ flexDirection: "row" }}>
        <View style={{ width: axisWidth, height: plotHeight }}>
          {ticks.map((v) => (
            <T
              key={v}
              variant="caption2"
              tone="faint"
              style={[
                styles.yLabel,
                { top: Math.min(y(v) - 7, plotHeight - 14) },
              ]}
            >
              {`${Math.round(v * 100)}%`}
            </T>
          ))}
        </View>
        <View style={{ width: plotWidth, height: plotHeight }}>
          <View style={[styles.base, { backgroundColor: colors.line }]} />
          {width > 0
            ? bins
                .filter((b) => b.share > 0 && b.t >= from && b.t <= to)
                .map((b) => {
                  const h = Math.max((b.share / top) * plotHeight, 2);
                  return (
                    <View
                      key={b.t}
                      style={{
                        position: "absolute",
                        left: x(b.t) - barWidth / 2,
                        bottom: 0,
                        width: barWidth,
                        height: h,
                        borderRadius: barWidth / 2,
                        backgroundColor: colors.ink,
                        opacity: 0.35 + 0.65 * Math.min(b.share / top, 1),
                      }}
                    />
                  );
                })
            : null}
        </View>
      </View>
      <View style={{ marginLeft: axisWidth, height: axisHeight }}>
        {width > 0
          ? hourTicks(from, to).map((t) => (
              <T
                key={t}
                variant="caption2"
                tone="faint"
                style={[styles.xLabel, { left: x(t) }]}
              >
                {new Date(t).toLocaleTimeString(undefined, { hour: "numeric" })}
              </T>
            ))
          : null}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  yLabel: { position: "absolute", left: 0, fontVariant: ["tabular-nums"] },
  xLabel: { position: "absolute", top: 4 },
  base: {
    position: "absolute",
    left: 0,
    right: 0,
    bottom: 0,
    height: StyleSheet.hairlineWidth,
  },
});
