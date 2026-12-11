/**
 * The logger container's own data, for the web build only (logger/dashboard.py
 * and logger/hubadmin.py, served by logger/webserver.py). Same origin, behind
 * the web session like /v1; hub-client knows nothing of it.
 *
 *   GET  /api/status            recording state, data rates, disk, gaps
 *   GET  /api/nights            one row per night (evening's local date), and the sleep detector's tally
 *   GET  /api/night/<day>       a night's summary with 30 s chart series
 *   GET  /api/hub               hub checks, update status, storage, devices, logs
 *   GET  /api/hub/update        the logger's update view
 *   POST /api/hub/update/check  look for a release
 *   POST /api/hub/update/install|rollback   X-Admin-Token
 *   GET  /files/raw|state/<name>             hour-file downloads
 *
 * While EXPO_PUBLIC_MOCK_HUB is on (development), answers come from
 * src/dev/loggerFixtures.ts instead.
 */

import { useEffect, useSyncExternalStore } from 'react';

import { isMockHub } from '@/dev/MockHub';
import { reportSessionEnded } from '@/hub/webAuth';

// MARK: Shapes

export interface LoggerHealth {
  ok?: boolean;
  problems?: string[];
  lastRecordAgeSeconds?: number | null;
  rawConnected?: boolean;
  eventsConnected?: boolean;
  eventsLineAgeSeconds?: number | null;
  staleAfterSeconds?: number;
  freeBytes?: number;
  minFreeBytes?: number;
  uptimeSeconds?: number;
  gapsSinceStart?: number;
  lastError?: string | null;
  hubArchive?: { lastError?: string | null; sessions?: number | null };
  eightSleep?: { enabled?: boolean; lastError?: string | null; lastPull?: string | null };
}

export interface LoggerStatus {
  nowMs: number;
  timeZone: string;
  revision: string | null;
  recording: boolean;
  health: LoggerHealth;
  rawMBLastHour: number;
  rawMBToday: number;
  rawMBPerHourToday: number | null;
  rawFiles: number;
  rawBytesTotal: number;
  recentGaps: { ms: number; text: string }[];
  lastMetricsDay: string | null;
  lastEightSleepDay: string | null;
}

export interface InBed {
  inBedMs: number;
  exits: number;
  stretches: [number, number][];
  inMs: number | null;
  outMs: number | null;
}

export interface NightFile {
  kind: 'raw' | 'state';
  name: string;
  bytes: number;
  url: string;
  startMs?: number;
}

/** One row of /api/nights. `pending` rows have only sizes and files. */
export interface NightHead {
  night: string;
  pending?: boolean;
  timeZone?: string;
  rawBytes: number;
  stateBytes: number;
  files: NightFile[];
  records?: number;
  gapCount?: number;
  window?: { fromMs: number; toMs: number; binSeconds: number };
  coverage?: { minutes: number; covered: number; ratio: number | null; gaps: [number, number][] };
  inBed?: { source: string | null; sides: Partial<Record<'left' | 'right' | 'bed', InBed>> };
  markers?: [number, string][];
  /** `movement`: where the movement series came from, the hub's points ("hub") or the raw files ("raw"). */
  sources?: { state: boolean; metrics: string | null; eightSleep: boolean; movement?: string | null };
  /** The sleep detector's verdict for the night (logger/sleepdetect.py); null or missing before it has one. */
  sleep?: NightSleep | null;
}

/** One side's night as the sleep detector saw it. Times are unix ms; null means it did not happen. */
export interface SleepSide {
  inBedMs: number | null;
  /** When the first sleep began. */
  onsetMs: number | null;
  /** When the hub would have switched to Night: the moment that onset was known. */
  nightAtMs: number | null;
  /** When it would have switched to Dawn. */
  dawnAtMs: number | null;
  /** The end of the last asleep stretch; null while asleep or never asleep. */
  wakeMs: number | null;
  asleepNow?: boolean;
  /** Asleep stretches; the last one's end is null while still asleep. */
  stretches: [number, number | null][];
  dawnAfterMinutes?: number;
}

/** The detector's onset and wake against Eight Sleep's, minutes (positive: the detector was later). */
export interface SleepScore {
  side: 'left' | 'right' | null;
  refOnsetMs?: number;
  refWakeMs?: number;
  onsetErrorMin: number | null;
  wakeErrorMin: number | null;
  onsetWithinLimit: boolean | null;
  limitMin?: number;
}

export interface NightSleep {
  detector?: string | null;
  updatedMs?: number | null;
  /** When the clock schedule itself entered Night and Dawn. */
  clock?: Partial<Record<'left' | 'right', { nightMs: number | null; dawnMs: number | null }>> | null;
  sides?: Partial<Record<'left' | 'right', SleepSide>> | null;
  score?: SleepScore[] | null;
  variants?: Record<string, { score?: SleepScore[] | null }> | null;
}

export interface TallyNight {
  night: string;
  side: 'left' | 'right' | null;
  onsetErrorMin: number | null;
  wakeErrorMin: number | null;
  within: boolean;
}

/** `sleepShadow` of /api/nights: the newest scored nights against the shadow-mode pass mark. */
export interface SleepTally {
  scored: number;
  within: number;
  /** The pass mark: `needed` of `of` nights within `limitMin` minutes. */
  needed: number;
  of: number;
  limitMin: number;
  nights: TallyNight[];
  /** The other onset rules on the same nights, by rule name. */
  variants?: Record<string, { scored: number; within: number; nights: TallyNight[] }>;
}

/** /api/nights. */
export interface NightsAnswer {
  nights: NightHead[];
  sleepShadow?: SleepTally | null;
}

export interface NightSummary extends Required<Omit<NightHead, 'pending' | 'gapCount'>> {
  gapsLog: { ms: number; text: string }[];
  /** `x` is unix seconds per 30 s bin; the rest are columns of that length. */
  series: Record<string, (number | null)[]>;
}

export interface HubCheck {
  name: string;
  ok: boolean | null;
  value: string;
  detail: string | null;
}

export interface HubDiagnostics {
  loggerNowMs: number;
  adminEnabled: boolean;
  errors: Record<string, string>;
  checks?: HubCheck[];
  clockOffsetMs?: number;
}

export interface LoggerRelease {
  version: string;
  newer: boolean;
  notes?: string | null;
  pageUrl?: string | null;
  minAppVersion?: string | null;
}

export interface LoggerUpdateView {
  adminEnabled: boolean;
  statusError?: string | null;
  status?: { version?: string; channel?: string; previous?: string | null; last?: { result: string; to: string; reason?: string | null; atMs?: number | null } | null };
  offer?: { checkedMs: number | null; channel: string | null; release: LoggerRelease | null; error: string | null };
  job?: { kind: 'install' | 'rollback' | null; step: string | null; running: boolean; error: string | null; result: { result: string; to: string; reason?: string | null } | null };
}

// MARK: Requests

export class LoggerError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
    this.name = 'LoggerError';
  }
}

const useMock = __DEV__ && isMockHub;

/**
 * The error for a refused request. The container's "login required" 401
 * means the session ended, so the app goes back to sign-in; a wrong admin
 * token is also a 401, but not that one.
 */
function refused(status: number, error: string | undefined, path: string): LoggerError {
  if (status === 401 && error === 'login required') reportSessionEnded();
  return new LoggerError(status, error ?? `${path} answered ${status}`);
}

async function mock<T>(path: string): Promise<T> {
  // eslint-disable-next-line @typescript-eslint/no-require-imports -- development only
  const fixtures = require('@/dev/loggerFixtures') as { loggerFixture(path: string): unknown };
  await new Promise((r) => setTimeout(r, 120));
  const value = fixtures.loggerFixture(path);
  if (value === undefined) throw new LoggerError(404, 'not found');
  return value as T;
}

export async function loggerGet<T>(path: string): Promise<T> {
  if (useMock) return mock<T>(path);
  const res = await fetch(path, { credentials: 'same-origin', cache: 'no-store', headers: { Accept: 'application/json' } });
  const body = (await res.json().catch(() => ({}))) as { error?: string };
  if (!res.ok) throw refused(res.status, body.error, path);
  return body as T;
}

const ADMIN_KEY = 'bedussi.adminToken';

/** The hub admin token, kept in this browser like the old dashboard did. */
export const adminToken = {
  get(): string {
    try {
      return globalThis.localStorage?.getItem(ADMIN_KEY) ?? '';
    } catch {
      return '';
    }
  },
  set(token: string) {
    try {
      if (token) globalThis.localStorage?.setItem(ADMIN_KEY, token);
      else globalThis.localStorage?.removeItem(ADMIN_KEY);
    } catch {
      // private mode: the token lasts this page only
    }
  },
};

export async function loggerPost<T>(path: string, body: object = {}): Promise<T> {
  if (useMock) return mock<T>(path);
  const res = await fetch(path, {
    method: 'POST',
    credentials: 'same-origin',
    cache: 'no-store',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json', 'X-Admin-Token': adminToken.get() },
    body: JSON.stringify(body),
  });
  const reply = (await res.json().catch(() => ({}))) as { error?: string };
  if (!res.ok) throw refused(res.status, reply.error, path);
  return reply as T;
}

// MARK: Shared, polled reads

interface Entry {
  data: unknown;
  error: string | null;
  at: number;
  inFlight: boolean;
}

const entries = new Map<string, Entry>();
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());
const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => {
    listeners.delete(l);
  };
};

/** Fetches `path` now unless a fetch is running; keeps the last good answer on errors. */
export function refreshLogger(path: string): Promise<void> {
  const prev = entries.get(path);
  if (prev?.inFlight) return Promise.resolve();
  entries.set(path, { data: prev?.data, error: prev?.error ?? null, at: prev?.at ?? 0, inFlight: true });
  return loggerGet(path)
    .then((data) => {
      entries.set(path, { data, error: null, at: Date.now(), inFlight: false });
    })
    .catch((e: unknown) => {
      entries.set(path, { data: prev?.data, error: e instanceof Error ? e.message : String(e), at: Date.now(), inFlight: false });
    })
    .finally(emit);
}

/** Put a fresh answer in the shared store (after a POST that returns the new view). */
export function setLogger(path: string, data: unknown) {
  entries.set(path, { data, error: null, at: Date.now(), inFlight: false });
  emit();
}

/**
 * `path`'s JSON, shared by every component that asks, refetched every
 * `everyMs` while one is mounted (0: once, unless older than a minute).
 * `path` null asks for nothing.
 */
export function useLogger<T>(path: string | null, everyMs = 0): { data: T | undefined; error: string | null; loading: boolean } {
  const entry = useSyncExternalStore(subscribe, () => (path ? entries.get(path) : undefined));
  useEffect(() => {
    if (!path) return;
    const e = entries.get(path);
    const stale = !e || Date.now() - e.at > (everyMs || 60_000) / 2;
    if (stale) void refreshLogger(path);
    if (!everyMs) return;
    const timer = setInterval(() => void refreshLogger(path), everyMs);
    return () => clearInterval(timer);
  }, [path, everyMs]);
  return { data: entry?.data as T | undefined, error: entry?.error ?? null, loading: !entry || (entry.data === undefined && entry.error === null) };
}

// MARK: Formatting

export function byteText(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined) return '–';
  if (bytes >= 1e12) return `${(bytes / 1e12).toFixed(2)} TB`;
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} MB`;
  return `${Math.round(bytes / 1e3)} kB`;
}

export function ageText(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) return 'never';
  if (seconds < 90) return `${Math.round(seconds)} s`;
  if (seconds < 5400) return `${Math.round(seconds / 60)} min`;
  if (seconds < 172800) return `${(seconds / 3600).toFixed(1)} h`;
  return `${Math.round(seconds / 86400)} days`;
}

/** H:MM for a span. */
export function hoursText(ms: number): string {
  const m = Math.round(ms / 60000);
  return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}`;
}

/** "Wed 9 Dec" for a night key (its evening's date). */
export function nightTitle(day: string): string {
  const [y, m, d] = day.split('-').map(Number);
  return new Intl.DateTimeFormat(undefined, { weekday: 'short', day: 'numeric', month: 'short', timeZone: 'UTC' }).format(
    new Date(Date.UTC(y!, m! - 1, d!)),
  );
}

/** The night key (evening's local date, YYYY-MM-DD) that owns `ms`: noon to noon, as the logger keys them. */
export function nightOf(ms: number): string {
  const d = new Date(ms);
  if (d.getHours() < 12) d.setDate(d.getDate() - 1);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}
