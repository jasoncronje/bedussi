/**
 * Nights imported from Eight Sleep (GET /v1/imports/eight-sleep/<profile id>),
 * shown beside the hub's own: one list of nights per profile, keyed by the
 * evening they started (noon to noon, as the logger keys them). Where both
 * have a night, Bedussi's wins and the Eight Sleep one is left out, as the
 * iOS app's BedStore.loadNights does.
 */

import type { ImportedNight, Session } from '@bedussi/hub-client';
import { useEffect, useState } from 'react';

import { useHub } from '@/hub/context';
import { nightOf } from '@/web/loggerApi';

import type { Metric } from './metrics';

/** How many imported nights to read: about four months, the hub's limit is 400. */
const importLimit = 120;

const cache = new Map<string, ImportedNight[]>();

/** A profile's imported nights, most recent first; empty when it has none or the hub predates imports. */
export function useImportedNights(profileId: string | null | undefined): { nights: ImportedNight[]; loading: boolean } {
  const { client } = useHub();
  const id = profileId ?? '';
  const [nights, setNights] = useState<ImportedNight[]>(() => cache.get(id) ?? []);
  const [loading, setLoading] = useState(id !== '' && !cache.has(id));
  const [seenID, setSeenID] = useState(id);
  if (seenID !== id) {
    setSeenID(id);
    setNights(cache.get(id) ?? []);
    setLoading(id !== '' && !cache.has(id));
  }
  useEffect(() => {
    if (!client || !id) return;
    let live = true;
    client
      .eightSleepNights(id, { limit: importLimit })
      .then((list) => {
        cache.set(id, list);
        if (live) setNights(list);
      })
      // A hub without imports (404) or a refusal: just the hub's own nights.
      .catch(() => {})
      .finally(() => live && setLoading(false));
    return () => {
      live = false;
    };
  }, [client, id]);
  return { nights, loading };
}

/** One night of a profile, from either source. */
export type SleepNight =
  | { source: 'bedussi'; key: string; inMs: number; outMs: number; session: Session }
  | { source: 'eightSleep'; key: string; inMs: number; outMs: number; imported: ImportedNight };

/** The night key an imported night belongs to: the evening it started. */
export const importedKey = (n: ImportedNight) => nightOf(n.presenceStartMs);

/** Bedussi's nights and Eight Sleep's in one list, oldest first, one per evening; Bedussi's wins. */
export function mergeNights(sessions: Session[], imported: ImportedNight[]): SleepNight[] {
  const out: SleepNight[] = sessions.map((s) => ({ source: 'bedussi', key: `s${s.id}`, inMs: s.inMs, outMs: s.outMs, session: s }));
  const own = new Set(sessions.map((s) => nightOf(s.inMs)));
  const seen = new Set<string>();
  for (const n of imported) {
    const day = importedKey(n);
    if (own.has(day) || seen.has(day)) continue;
    seen.add(day);
    out.push({ source: 'eightSleep', key: `es-${n.day}`, inMs: n.presenceStartMs, outMs: n.presenceEndMs, imported: n });
  }
  return out.sort((a, b) => a.outMs - b.outMs);
}

/** An imported night's series for a metric, inside its time in bed. */
export function importedSeries(n: ImportedNight, metric: Metric): [number, number][] {
  const s = n.series ?? {};
  if (metric === 'movement') return []; // Eight Sleep's import has none
  const points = metric === 'heartRate' ? s.heartRate : metric === 'breathingRate' ? s.breathingRate : metric === 'hrv' ? s.hrv : s.bedTempC;
  return (points ?? []).filter(([t]) => t >= n.presenceStartMs && t <= n.presenceEndMs);
}

/** An imported night's figure for a metric: Eight Sleep's own for the vitals, the bed temperature's mean. */
export function importedAverage(n: ImportedNight, metric: Metric): number | null {
  if (metric === 'heartRate') return n.heartRate ?? null;
  if (metric === 'breathingRate') return n.breathingRate ?? null;
  if (metric === 'hrv') return n.hrv ?? null;
  if (metric === 'movement') return null;
  const temps = importedSeries(n, 'bedTemperature');
  return temps.length ? temps.reduce((a, [, v]) => a + v, 0) / temps.length : null;
}

/** The stretches Eight Sleep scored as asleep, from its stages laid end to end from bed-in. */
export function asleepStretches(n: ImportedNight): [number, number][] {
  const out: [number, number][] = [];
  let t = n.presenceStartMs;
  for (const { stage, seconds } of n.stages ?? []) {
    const end = t + seconds * 1000;
    if (stage !== 'awake' && stage !== 'out') {
      const last = out[out.length - 1];
      if (last && last[1] === t) last[1] = end;
      else out.push([t, end]);
    }
    t = end;
  }
  return out;
}
