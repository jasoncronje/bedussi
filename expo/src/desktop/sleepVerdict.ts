/**
 * The sleep detector's verdict (logger/sleepdetect.py, `sleep` in a night's
 * summary and `sleepShadow` in /api/nights) worked into what the Night and
 * Nights pages draw for one profile. A night from before the detector has no
 * `sleep`: everything here then answers null, and the pages draw nothing.
 * No imports but types, so `node --test` runs it as it is.
 */

import type { Zone } from '@bedussi/hub-client';

import type { NightSleep, SleepScore, SleepSide, SleepTally, TallyNight } from '@/web/loggerApi';

type Side = 'left' | 'right';
const SIDES: Side[] = ['left', 'right'];

export interface StageTimes {
  nightMs: number | null;
  dawnMs: number | null;
}

export interface SleepVerdict {
  side: Side;
  /** Asleep stretches, closed: one still open ends at the detector's last update. */
  stretches: [number, number][];
  asleepMs: number;
  onsetMs: number | null;
  /** When the hub would have switched, had it followed sleep. */
  bySleep: StageTimes;
  /** When the clock schedule did switch. */
  byClock: StageTimes;
  /** The onset and wake error against Eight Sleep, once its night is in. */
  score: SleepScore | null;
}

const ms = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) && v > 0 ? v : null);

const sawSomething = (s: SleepSide | undefined): s is SleepSide => !!s && (ms(s.inBedMs) !== null || ms(s.onsetMs) !== null || (s.stretches?.length ?? 0) > 0);

/**
 * The detector's night for a profile: its own side; a whole-bed profile
 * reads the side that slept (the left when both did). Null when the detector
 * has nothing for that side.
 */
export function sleepFor(sleep: NightSleep | null | undefined, zone: Zone): SleepVerdict | null {
  const sides = sleep?.sides;
  if (!sides) return null;
  const order = zone === 'both' ? [...SIDES].sort((a, b) => Number(ms(sides[b]?.onsetMs) !== null) - Number(ms(sides[a]?.onsetMs) !== null)) : [zone];
  const side = order.find((s) => sawSomething(sides[s]));
  if (!side) return null;
  const d = sides[side]!;
  const openEnd = ms(sleep?.updatedMs);
  const stretches: [number, number][] = [];
  for (const pair of d.stretches ?? []) {
    const from = ms(pair?.[0]);
    const to = ms(pair?.[1]) ?? openEnd;
    if (from !== null && to !== null && to > from) stretches.push([from, to]);
  }
  const clock = sleep?.clock?.[side];
  return {
    side,
    stretches,
    asleepMs: stretches.reduce((sum, [a, b]) => sum + (b - a), 0),
    onsetMs: ms(d.onsetMs),
    bySleep: { nightMs: ms(d.nightAtMs), dawnMs: ms(d.dawnAtMs) },
    byClock: { nightMs: ms(clock?.nightMs), dawnMs: ms(clock?.dawnMs) },
    score: (sleep?.score ?? []).find((sc) => sc?.side === side && typeof sc.onsetErrorMin === 'number') ?? null,
  };
}

/** Whether either schedule has a time to draw. */
export function hasStages(v: SleepVerdict): boolean {
  return [v.bySleep, v.byClock].some((s) => s.nightMs !== null || s.dawnMs !== null);
}

/** "23:41 to 03:41", "23:41, no Dawn", or null when the stage never began. */
export function stageText(s: StageTimes, clock: (ms: number) => string): string | null {
  if (s.nightMs === null && s.dawnMs === null) return null;
  if (s.nightMs === null) return `Dawn ${clock(s.dawnMs!)}`;
  return s.dawnMs === null ? `${clock(s.nightMs)}, no Dawn` : `${clock(s.nightMs)} to ${clock(s.dawnMs)}`;
}

/** The verdict's lines for the night's Marks list, as the logger's own marks are: [ms, text]. */
export function stageMarks(v: SleepVerdict, clock: (ms: number) => string): [number, string][] {
  const out: [number, string][] = [];
  const add = (t: number | null, text: string) => {
    if (t !== null) out.push([t, text]);
  };
  add(v.bySleep.nightMs, v.onsetMs === null ? 'Night by sleep' : `Night by sleep, asleep since ${clock(v.onsetMs)}`);
  add(v.bySleep.dawnMs, 'Dawn by sleep');
  add(v.byClock.nightMs, 'Night by clock');
  add(v.byClock.dawnMs, 'Dawn by clock');
  return out.sort((a, b) => a[0] - b[0]);
}

/** "4 min after Eight Sleep" for an onset error in minutes (positive: the detector was later). */
export function errorText(minutes: number | null | undefined): string | null {
  if (typeof minutes !== 'number' || !Number.isFinite(minutes)) return null;
  const m = Math.round(Math.abs(minutes));
  if (m === 0) return 'Same minute as Eight Sleep';
  return `${m} min ${minutes > 0 ? 'after' : 'before'} Eight Sleep`;
}

/** "+4", "−12", "0" for a tally cell. */
export function signedMinutes(minutes: number | null | undefined): string {
  if (typeof minutes !== 'number' || !Number.isFinite(minutes)) return '–';
  const m = Math.round(minutes);
  return m > 0 ? `+${m}` : m < 0 ? `−${-m}` : '0';
}

const VARIANT_NAMES: Record<string, string> = {
  'still-15': '15 still minutes',
  'still-20': '20 still minutes',
  'move-only': 'Movement only',
};

export interface ZoneTally {
  scored: number;
  within: number;
  needed: number;
  of: number;
  limitMin: number;
  /** Oldest first, as the trend reads. */
  nights: TallyNight[];
  variants: { name: string; title: string; scored: number; within: number }[];
}

/**
 * The 14-night tally for a profile: a side's profile counts its side's
 * nights, a whole-bed profile all of them. Null when no night is scored yet.
 */
export function tallyFor(tally: SleepTally | null | undefined, zone: Zone): ZoneTally | null {
  if (!tally || !Array.isArray(tally.nights)) return null;
  const mine = (n: TallyNight) => zone === 'both' || n.side === zone;
  const nights = tally.nights.filter(mine);
  if (!nights.length) return null;
  const variants = Object.entries(tally.variants ?? {})
    .map(([name, v]) => {
      const ns = (v?.nights ?? []).filter(mine);
      return { name, title: VARIANT_NAMES[name] ?? name, scored: ns.length, within: ns.filter((n) => n.within).length };
    })
    .filter((v) => v.scored > 0);
  return {
    scored: nights.length,
    within: nights.filter((n) => n.within).length,
    needed: tally.needed ?? 12,
    of: tally.of ?? 14,
    limitMin: tally.limitMin ?? 10,
    nights: [...nights].reverse(),
    variants,
  };
}
