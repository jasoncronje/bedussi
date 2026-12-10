/** MetricChart's plot in Skia: a Catmull-Rom line over a fading area, and a dashed average rule. */

import { Canvas, DashPathEffect, LinearGradient, Path, Skia, vec } from '@shopify/react-native-skia';
import { useMemo } from 'react';

import type { PlotProps } from './MetricChart';

/** The SVG path of a Catmull-Rom curve through `points`, as `.interpolationMethod(.catmullRom)`. */
function curve(points: { x: number; y: number }[]): string {
  if (points.length === 0) return '';
  let d = `M ${points[0]!.x} ${points[0]!.y}`;
  for (let i = 0; i < points.length - 1; i++) {
    const p0 = points[i - 1] ?? points[i]!;
    const p1 = points[i]!;
    const p2 = points[i + 1]!;
    const p3 = points[i + 2] ?? p2;
    const c1x = p1.x + (p2.x - p0.x) / 6;
    const c1y = p1.y + (p2.y - p0.y) / 6;
    const c2x = p2.x - (p3.x - p1.x) / 6;
    const c2y = p2.y - (p3.y - p1.y) / 6;
    d += ` C ${c1x} ${c1y} ${c2x} ${c2y} ${p2.x} ${p2.y}`;
  }
  return d;
}

/** `ink` at `alpha`, for a hex or rgb(a) colour. */
function withAlpha(color: string, alpha: number): string {
  const c = Skia.Color(color);
  return `rgba(${Math.round(c[0]! * 255)}, ${Math.round(c[1]! * 255)}, ${Math.round(c[2]! * 255)}, ${alpha})`;
}

export default function MetricChartSkia({ width, height, points, rule, ink, faint }: PlotProps) {
  const { line, area, ruleLine } = useMemo(() => {
    const d = curve(points);
    const first = points[0];
    const last = points[points.length - 1];
    const areaD = first && last ? `${d} L ${last.x} ${height} L ${first.x} ${height} Z` : '';
    return {
      line: Skia.Path.MakeFromSVGString(d),
      area: Skia.Path.MakeFromSVGString(areaD),
      ruleLine: rule === null ? null : Skia.Path.MakeFromSVGString(`M 0 ${rule} L ${width} ${rule}`),
    };
  }, [points, height, width, rule]);

  return (
    <Canvas style={{ width, height }}>
      {area ? (
        <Path path={area}>
          <LinearGradient start={vec(0, 0)} end={vec(0, height)} colors={[withAlpha(ink, 0.14), withAlpha(ink, 0)]} />
        </Path>
      ) : null}
      {line ? <Path path={line} style="stroke" strokeWidth={1.5} strokeCap="round" strokeJoin="round" color={ink} /> : null}
      {ruleLine ? (
        <Path path={ruleLine} style="stroke" strokeWidth={1} color={faint}>
          <DashPathEffect intervals={[3, 4]} />
        </Path>
      ) : null}
    </Canvas>
  );
}
