/**
 * Eight Sleep's private app API, read only: sign in, list the sleepers on
 * the bed, read nightly trends, and copy them to the hub a month at a time
 * (EightSleepCloud.swift, EightSleepImport.swift, docs/IMPORT.md). It can
 * change without notice. Android only: browsers refuse these calls (CORS).
 */

import type { HubClient, ImportedNight, SeriesPoint, Side } from '@bedussi/hub-client';

export class EightSleepError extends Error {}

const signInRefused = () => new EightSleepError("Eight Sleep didn't accept that email and password.");
const unexpected = (what: string) => new EightSleepError(`Eight Sleep answered in a way this app doesn't understand (${what}).`);
const notShared = () =>
  new EightSleepError("Eight Sleep doesn't let this login read that sleeper's nights. They can import with their own login.");

export interface Account {
  token: string;
  /** The signed-in sleeper. */
  userID: string;
}

/** Someone whose nights this login can read. */
export interface Sleeper {
  id: string;
  /** First name, as set in the Eight Sleep app. */
  name: string | null;
  /** The side Eight Sleep has them on now. */
  side: Side | null;
  isYou: boolean;
}

const authURL = 'https://auth-api.8slp.net/v1/tokens';
const apiURL = 'https://client-api.8slp.net/v1';
// The Eight Sleep app's own client, as published in the open-source Home
// Assistant integration (pyEight).
const clientID = '0894c7f33bb94800a03f1f4df13a4f38';
const clientSecret = 'f0954a3ed5763ba3d06834c73731a32f15f168f47d4f164751275def86db0c76';
/** How long after leaving the bed a night counts as over, even while Eight Sleep still calls the day `incomplete`. */
const settleMs = 3600 * 1000;

type Json = Record<string, unknown>;
const obj = (v: unknown): Json | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Json) : null);
const str = (v: unknown): string | null => (typeof v === 'string' ? v : null);
const side = (v: unknown): Side | null => (v === 'left' || v === 'right' ? v : null);

async function perform(url: string, init: RequestInit = {}, signal?: AbortSignal): Promise<{ status: number; body: unknown }> {
  let res: Response;
  try {
    res = await fetch(url, { ...init, headers: { Accept: 'application/json', ...(init.headers as Record<string, string>) }, signal });
  } catch (e) {
    if (signal?.aborted) throw e;
    throw new EightSleepError(`Couldn't reach Eight Sleep. ${e instanceof Error ? e.message : String(e)}`);
  }
  const text = await res.text().catch(() => '');
  let body: unknown = null;
  try {
    body = JSON.parse(text);
  } catch {}
  return { status: res.status, body };
}

/** Signs in. The password is sent once and not kept. */
export async function signIn(email: string, password: string, signal?: AbortSignal): Promise<Account> {
  const { status, body } = await perform(
    authURL,
    {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ client_id: clientID, client_secret: clientSecret, grant_type: 'password', username: email.trim(), password }),
    },
    signal,
  );
  if (status === 400 || status === 401 || status === 403) throw signInRefused();
  const token = str(obj(body)?.access_token);
  const userID = str(obj(body)?.userId);
  if (status !== 200 || !token || !userID) throw unexpected(`sign-in ${status}`);
  return { token, userID };
}

async function get(account: Account, path: string, signal?: AbortSignal): Promise<Json> {
  const { status, body } = await perform(`${apiURL}/${path}`, { headers: { Authorization: `Bearer ${account.token}` } }, signal);
  if (status === 401) throw signInRefused();
  const o = obj(body);
  if (status !== 200 || !o) throw unexpected(`${path.split('/')[0]} ${status}`);
  return o;
}

/** The signed-in person first, then the other side's sleeper, if any. */
export async function sleepers(account: Account, signal?: AbortSignal): Promise<Sleeper[]> {
  const me = obj((await get(account, 'users/me', signal)).user) ?? {};
  const current = obj(me.currentDevice);
  const deviceID = str(current?.id) ?? (Array.isArray(me.devices) ? str(me.devices[0]) : null);
  let sides: Json = {};
  if (deviceID) {
    sides = obj((await get(account, `devices/${encodeURIComponent(deviceID)}?filter=leftUserId,rightUserId`, signal)).result) ?? {};
  }
  const out: Sleeper[] = [{ id: account.userID, name: str(me.firstName), side: side(current?.side), isYou: true }];
  for (const s of ['left', 'right'] as const) {
    const id = str(sides[`${s}UserId`]);
    if (!id) continue;
    if (id === account.userID) out[0]!.side = s;
    else if (!out.some((o) => o.id === id)) out.push({ id, name: null, side: s, isYou: false });
  }
  for (const sleeper of out) {
    if (sleeper.isYou) continue;
    // A partner whose profile this login can't read still gets a row.
    try {
      sleeper.name = str(obj((await get(account, `users/${encodeURIComponent(sleeper.id)}`, signal)).user)?.firstName);
    } catch (e) {
      if (signal?.aborted) throw e;
    }
  }
  return out;
}

const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const ms = (v: unknown): number | null => {
  if (typeof v !== 'string') return null;
  const t = Date.parse(v);
  return Number.isFinite(t) ? t : null;
};

/** One day of Eight Sleep's trends, or null when it has no finished session. */
export function nightFromDay(d: Json, endedBefore = -Infinity): ImportedNight | null {
  const incomplete = d.incomplete === true;
  const day = str(d.day);
  const sessions = (Array.isArray(d.sessions) ? d.sessions : []).map(obj).filter((s): s is Json => s !== null);
  const main = sessions.find((s) => str(s.id) === str(d.mainSessionId)) ?? sessions[0] ?? null;
  const start = ms(d.presenceStart);
  const end = ms(d.presenceEnd);
  if (!day || start === null || end === null || end < start || (incomplete && end > endedBefore)) return null;
  const quality = obj(d.sleepQualityScore);
  const current = (key: string) => num(obj(quality?.[key])?.current);
  const ts = obj(main?.timeseries) ?? {};
  const points = (key: string): SeriesPoint[] =>
    (Array.isArray(ts[key]) ? (ts[key] as unknown[]) : []).flatMap((pair) => {
      if (!Array.isArray(pair) || pair.length !== 2) return [];
      const t = ms(pair[0]);
      const v = num(pair[1]);
      return t !== null && v !== null ? [[t, v] as SeriesPoint] : [];
    });
  const hourly = points('nemeanRespiratoryRate');
  return {
    day,
    side: side(obj(main?.device)?.side),
    presenceStartMs: start,
    presenceEndMs: end,
    sessionId: str(main?.id),
    sleepStartMs: ms(d.sleepStart),
    sleepEndMs: ms(d.sleepEnd),
    timeZone: str(main?.timezone),
    presenceSeconds: num(d.presenceDuration),
    sleepSeconds: num(d.sleepDuration),
    deepSeconds: num(d.deepDuration),
    remSeconds: num(d.remDuration),
    lightSeconds: num(d.lightDuration),
    awakeSeconds: num(obj(main?.stageSummary)?.awakeDuration),
    wasoSeconds: num(d.wasoDuration),
    score: incomplete ? null : num(d.score),
    heartRate: current('heartRate'),
    hrv: current('hrv'),
    breathingRate: current('respiratoryRate'),
    tossAndTurns: num(d.tnt),
    snoreSeconds: num(d.snoreDuration),
    stages: (Array.isArray(main?.stages) ? (main.stages as unknown[]) : []).flatMap((s) => {
      const stage = str(obj(s)?.stage);
      const seconds = num(obj(s)?.duration);
      return stage && seconds !== null ? [{ stage, seconds }] : [];
    }),
    series: {
      heartRate: points('heartRate'),
      // `rmssd` is the series behind the HRV the Eight Sleep app shows.
      hrv: points('rmssd'),
      breathingRate: hourly.length > 0 ? hourly : points('respiratoryRate'),
      bedTempC: points('tempBedC'),
      roomTempC: points('tempRoomC'),
    },
  };
}

const wait = (ms: number, signal?: AbortSignal) =>
  new Promise<void>((resolve, reject) => {
    const t = setTimeout(resolve, ms);
    signal?.addEventListener('abort', () => {
      clearTimeout(t);
      reject(new Error('Stopped'));
    });
  });

/** One sleeper's nights from `from` to `to` (inclusive YYYY-MM-DD days in `timeZone`). */
export async function nights(account: Account, userID: string, from: string, to: string, timeZone: string, signal?: AbortSignal): Promise<ImportedNight[]> {
  const query = new URLSearchParams({
    tz: timeZone,
    from,
    to,
    'include-main': 'false',
    'include-all-sessions': 'true',
    'model-version': 'v2',
  });
  const url = `${apiURL}/users/${encodeURIComponent(userID)}/trends?${query.toString()}`;
  for (let attempt = 0; ; attempt++) {
    const { status, body } = await perform(url, { headers: { Authorization: `Bearer ${account.token}` } }, signal);
    if (status === 429 && attempt < 3) {
      await wait(5000 * (attempt + 1), signal);
      continue;
    }
    if (status === 401) throw signInRefused();
    if (status === 403) throw notShared();
    const days = obj(body)?.days;
    if (status !== 200 || !Array.isArray(days)) throw unexpected(`trends ${status}`);
    const endedBefore = Date.now() - settleMs;
    return days.flatMap((d) => {
      const o = obj(d);
      const night = o ? nightFromDay(o, endedBefore) : null;
      return night ? [night] : [];
    });
  }
}

// MARK: The import

export interface Progress {
  /** The sleeper being read now. */
  sleeper: string | null;
  monthsRead: number;
  nightsSaved: number;
  /** The oldest day saved so far, YYYY-MM-DD. */
  oldestDay: string | null;
  isFinished: boolean;
}

export interface Mapping {
  sleeper: Sleeper;
  profileID: string;
}

const windowDays = 31;
const emptyWindowsToStop = 12;
const earliest = '2014-01-01';

const pad = (n: number) => String(n).padStart(2, '0');
const dayOf = (date: Date) => `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
const addDays = (date: Date, days: number) => new Date(date.getFullYear(), date.getMonth(), date.getDate() + days);
const minDay = (a: string | null, b: string | null) => (a === null ? b : b === null ? a : a < b ? a : b);

export const localTimeZone = () => {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  } catch {
    return 'UTC';
  }
};

/**
 * Imports each mapped sleeper in turn: walks back a month at a time from
 * today, sending each month's nights to the hub as it goes (20 a request),
 * until Eight Sleep has had nothing for a year or back to 2014. Running it
 * again replaces the nights already there.
 */
export async function runImport(
  mappings: Mapping[],
  account: Account,
  hub: HubClient,
  progress: (p: Progress) => void,
  signal?: AbortSignal,
): Promise<Progress> {
  const timeZone = localTimeZone();
  const total: Progress = { sleeper: null, monthsRead: 0, nightsSaved: 0, oldestDay: null, isFinished: false };
  for (const mapping of mappings) {
    const name = mapping.sleeper.name ?? 'Eight Sleep';
    const now = new Date();
    let end = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    let emptyInARow = 0;
    while (emptyInARow < emptyWindowsToStop) {
      if (signal?.aborted) throw new Error('Stopped');
      const start = addDays(end, -(windowDays - 1));
      const to = dayOf(end);
      const from = dayOf(start) < earliest ? earliest : dayOf(start);
      const found = await nights(account, mapping.sleeper.id, from, to, timeZone, signal);
      for (let i = 0; i < found.length; i += 20) {
        if (signal?.aborted) throw new Error('Stopped');
        total.nightsSaved += await hub.importEightSleep({ profileId: mapping.profileID, nights: found.slice(i, i + 20) });
      }
      for (const n of found) total.oldestDay = minDay(total.oldestDay, n.day);
      emptyInARow = found.length === 0 ? emptyInARow + 1 : 0;
      total.monthsRead += 1;
      progress({ ...total, sleeper: name });
      if (from === earliest) break;
      end = addDays(start, -1);
    }
  }
  const done = { ...total, sleeper: null, isFinished: true };
  progress(done);
  return done;
}
