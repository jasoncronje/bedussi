/**
 * A night's numbers for one profile, from the logger's summary
 * (logger/dashboard.py) and the hub's sessions. A profile on one side reads
 * that side; a whole-bed profile reads both and averages them, as the
 * phone's metric screen does with a whole-bed night's points.
 */

import type { Session, Zone } from '@bedussi/hub-client';

import { zoneSides } from '@/components/model';
import type { InBed, NightHead, NightSummary } from '@/web/loggerApi';

import type { Point, Span } from './NightCharts';

/** The logger's in-bed entry for a profile: its side, or for the whole bed `bed`, else the left. */
export function inBedFor(night: NightHead | NightSummary | undefined, zone: Zone): InBed | null {
  const sides = night?.inBed?.sides;
  if (!sides) return null;
  if (zone === 'both') return sides.bed ?? sides.left ?? sides.right ?? null;
  return sides[zone] ?? null;
}

/** One series for the profile: `<side>.<field>`, averaged across the zone's sides per bin. */
export function seriesFor(summary: NightSummary, zone: Zone, field: string, scale = 1): Point[] {
  const x = summary.series.x ?? [];
  const cols = zoneSides(zone).map((s) => summary.series[`${s}.${field}`] ?? []);
  return x.map((sec, i) => {
    let sum = 0;
    let n = 0;
    for (const col of cols) {
      const v = col[i];
      if (v !== null && v !== undefined) {
        sum += v;
        n += 1;
      }
    }
    return [(sec ?? 0) * 1000, n ? (sum / n) * scale : null];
  });
}

export function average(points: Point[], span?: Span): number | null {
  let sum = 0;
  let n = 0;
  for (const [t, v] of points) {
    if (v === null || (span && (t < span.fromMs || t > span.toMs))) continue;
    sum += v;
    n += 1;
  }
  return n ? sum / n : null;
}

/**
 * The part of the logger's 18:00 to 12:00 window worth drawing: an hour
 * either side of time in bed and heating, on whole hours.
 */
export function cropSpan(summary: NightSummary, zone: Zone, stretches: [number, number][]): Span {
  const window = { fromMs: summary.window.fromMs, toMs: summary.window.toMs };
  let lo = Infinity;
  let hi = -Infinity;
  for (const [a, b] of stretches) {
    lo = Math.min(lo, a);
    hi = Math.max(hi, b);
  }
  for (const [t, v] of seriesFor(summary, zone, 'targetLevel')) {
    if (v === null) continue;
    lo = Math.min(lo, t);
    hi = Math.max(hi, t);
  }
  if (!Number.isFinite(lo)) return window;
  const hour = 3_600_000;
  const from = new Date(lo - hour / 2);
  from.setMinutes(0, 0, 0);
  const to = new Date(hi + hour / 2);
  if (to.getMinutes() || to.getSeconds()) {
    to.setMinutes(0, 0, 0);
    to.setHours(to.getHours() + 1);
  }
  return { fromMs: Math.max(from.getTime(), window.fromMs), toMs: Math.min(to.getTime(), window.toMs) };
}

/** Whether a logger mark ("Alarm left", "Heating right on") concerns the zone. */
export function markFor(text: string, zone: Zone): boolean {
  if (zone === 'both') return true;
  const other = zone === 'left' ? 'right' : 'left';
  return !new RegExp(`\\b${other}\\b`).test(text);
}

/** The phone's words for a logger mark. */
export function markText(text: string, zone: Zone): string {
  const t = zone === 'both' ? text : text.replace(/ (left|right)\b/, '');
  return t.charAt(0).toUpperCase() + t.slice(1);
}

/** The hub's session for a night key (the session's in-bed time falls in that noon-to-noon night). */
export function sessionFor(sessions: Session[], day: string, nightOf: (ms: number) => string): Session | null {
  return sessions.find((s) => nightOf(s.inMs) === day) ?? null;
}
