/**
 * Development only: the logger's /api answers for the web build while
 * EXPO_PUBLIC_MOCK_HUB is on (src/web/loggerApi.ts). Made-up nights shaped
 * like logger/dashboard.py's summaries; no real data.
 */

import type { HubDiagnostics, LoggerStatus, LoggerUpdateView, NightFile, NightHead, NightSleep, NightSummary, SleepTally, TallyNight } from '@/web/loggerApi';
import { nightOf } from '@/web/loggerApi';

const BIN_S = 30;

const dayKey = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** Local `hour`:`minute` on the night's evening (hour < 12 is the next morning). */
function at(day: string, hour: number, minute = 0): number {
  const [y, m, d] = day.split('-').map(Number);
  const date = new Date(y!, m! - 1, d!, hour, minute);
  if (hour <= 12) date.setDate(date.getDate() + 1);
  return date.getTime();
}

function rng(seed: number) {
  let s = seed;
  return () => {
    s = (s * 16807) % 2147483647;
    return s / 2147483647;
  };
}

function nightKeys(): string[] {
  const out: string[] = [];
  const last = nightOf(Date.now());
  const [y, m, d] = last.split('-').map(Number);
  for (let i = 0; i < 9; i++) out.push(dayKey(new Date(y!, m! - 1, d! - i)));
  return out;
}

function files(day: string, index: number): NightFile[] {
  const out: NightFile[] = [];
  for (let h = 0; h < 18; h++) {
    const startMs = at(day, (18 + h) % 24);
    const stamp = new Date(startMs).toISOString().slice(0, 13).replace(/[-T]/g, '');
    out.push({ kind: 'raw', name: `night-${stamp.slice(0, 8)}T${stamp.slice(8)}Z.txt.gz`, bytes: 22e6 + ((h * 7 + index) % 5) * 1.3e6, url: '#', startMs });
    out.push({ kind: 'state', name: `state-${stamp.slice(0, 8)}T${stamp.slice(8)}Z.jsonl.gz`, bytes: 2.1e6, url: '#', startMs });
  }
  return out;
}

function summary(day: string, index: number): NightSummary {
  const random = rng(97 + index * 13);
  const fromMs = at(day, 18);
  const toMs = at(day, 12);
  const n = (toMs - fromMs) / (BIN_S * 1000);
  const inMs = at(day, 23, (index * 11) % 40);
  const outMs = at(day, 6, 40 + ((index * 7) % 25));
  const exit: [number, number] = [at(day, 3, 12), at(day, 3, 18)];
  const x: number[] = [];
  const series: Record<string, (number | null)[]> = { x };
  const keys = ['bedC', 'targetLevel', 'currentLevel', 'hr', 'br', 'hrv', 'movement'];
  for (const side of ['left', 'right']) for (const k of keys) series[`${side}.${k}`] = [];
  const bedtime = at(day, 22, 30);
  const night = at(day, 23, 30);
  const dawn = at(day, 3, 30);
  const off = at(day, 7, 0);
  const walk: Record<string, number> = {};
  const wander = (key: string, scale: number) => {
    walk[key] = (walk[key] ?? 0) * 0.92 + (random() - 0.5) * scale;
    return walk[key]!;
  };
  for (let i = 0; i < n; i++) {
    const t = fromMs + i * BIN_S * 1000;
    x.push(t / 1000);
    const inBed = t >= inMs && t < outMs && !(t >= exit[0] && t < exit[1]);
    const share = Math.min(Math.max((t - inMs) / (outMs - inMs), 0), 1);
    for (const [s, side] of ['left', 'right'].entries()) {
      const target = t < bedtime - 30 * 60000 || t >= off ? null : t < night ? -10 : t < dawn ? -50 : 0;
      series[`${side}.targetLevel`]!.push(target);
      series[`${side}.currentLevel`]!.push(target === null ? null : target + wander(`${side}c`, 2));
      series[`${side}.bedC`]!.push(Math.round((inBed ? 31.2 - 1.2 * Math.sin(share * Math.PI) : 24.6) * 10 + wander(`${side}b`, 1.2)) / 10);
      series[`${side}.hr`]!.push(inBed ? Math.round((58 + s * 2 - 6 * Math.sin(share * Math.PI) + wander(`${side}h`, 2.4)) * 10) / 10 : null);
      series[`${side}.br`]!.push(inBed ? Math.round((14.2 + s * 0.6 - 1.1 * Math.sin(share * Math.PI) + wander(`${side}r`, 0.5)) * 10) / 10 : null);
      series[`${side}.hrv`]!.push(inBed ? Math.round((48 + 16 * Math.sin(share * Math.PI) + wander(`${side}v`, 8)) * 10) / 10 : null);
      // Restless while falling asleep and before getting up; a turn (a 30 s bin or two) every so often between.
      const settling = share < 0.05 ? 0.5 * (1 - share / 0.05) : share > 0.97 ? 0.4 : 0;
      const turning = random() < 0.012 ? 0.2 + random() * 0.5 : 0;
      series[`${side}.movement`]!.push(inBed ? Math.round(Math.min(settling * random() + turning, 1) * 1000) / 1000 : null);
    }
  }
  const stretches: [number, number][] = [
    [inMs, exit[0]],
    [exit[1], outMs],
  ];
  const inBedMs = outMs - inMs - (exit[1] - exit[0]);
  const bed = { inBedMs, exits: 1, stretches, inMs, outMs };
  const fileList = files(day, index);
  const gaps: [number, number][] = index % 3 === 0 ? [[at(day, 3, 41), at(day, 3, 43)]] : [];
  return {
    night: day,
    timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
    rawBytes: fileList.filter((f) => f.kind === 'raw').reduce((a, f) => a + f.bytes, 0),
    stateBytes: fileList.filter((f) => f.kind === 'state').reduce((a, f) => a + f.bytes, 0),
    files: fileList,
    records: 2_140_000 + index * 3100,
    window: { fromMs, toMs, binSeconds: BIN_S },
    coverage: { minutes: 1080, covered: 1080 - gaps.length * 2, ratio: gaps.length ? 0.998 : 1, gaps },
    inBed: { source: 'sessions', sides: { left: bed, right: { ...bed, inMs: inMs + 12 * 60000, stretches: [[inMs + 12 * 60000, outMs + 35 * 60000]], outMs: outMs + 35 * 60000, inBedMs: outMs - inMs + 23 * 60000, exits: 0 }, bed } },
    markers: [
      [at(day, 22, 0), 'Heating left on'],
      [at(day, 6, 30), 'Alarm left'],
      [at(day, 7, 0), 'Heating left off'],
    ],
    sources: { state: true, metrics: 'archive', eightSleep: false },
    gapsLog: gaps.map(([a]) => ({ ms: a, text: 'raw: stream stalled, reconnected after 110 s' })),
    sleep: sleepOf(day, index, inMs, outMs, exit),
    series,
  };
}

/**
 * The sleep detector's night, as logger/sleepdetect.py night_score() gives
 * it. The two oldest nights have none (from before the detector); the newest
 * is still asleep with no Dawn yet; one night the sleeper never slept.
 */
function sleepOf(day: string, index: number, inMs: number, outMs: number, exit: [number, number]): NightSleep | null {
  if (index >= 7) return null;
  const min = 60_000;
  const none = { inBedMs: null, onsetMs: null, nightAtMs: null, dawnAtMs: null, wakeMs: null, asleepNow: false, stretches: [], dawnAfterMinutes: 240 };
  const clock = { nightMs: at(day, 23, 30), dawnMs: at(day, 3, 30) };
  if (index === 4) {
    return { detector: 'baseline-1', updatedMs: outMs, clock: { left: clock, right: clock }, sides: { left: { ...none, inBedMs: inMs }, right: { ...none, inBedMs: inMs } }, score: [], variants: {} };
  }
  const onsetMs = inMs + (14 + ((index * 5) % 9)) * min;
  const wakeMs = outMs - 9 * min;
  const live = index === 0;
  const errors = [3.5, -2, 14.5, 6, 0, -8.5, 1.5];
  const left = {
    inBedMs: inMs,
    onsetMs,
    nightAtMs: onsetMs + 10 * min,
    dawnAtMs: live ? null : onsetMs + 240 * min,
    wakeMs: live ? null : wakeMs,
    asleepNow: live,
    stretches: [
      [onsetMs, exit[0] - 4 * min],
      [exit[1] + 11 * min, live ? null : wakeMs],
    ] as [number, number | null][],
    dawnAfterMinutes: 240,
  };
  const row = (e: number) => ({ side: 'left' as const, onsetErrorMin: e, wakeErrorMin: -4, onsetWithinLimit: Math.abs(e) <= 10, limitMin: 10 });
  return {
    detector: 'baseline-1',
    updatedMs: live ? at(day, 5, 10) : outMs,
    clock: { left: live ? { ...clock, dawnMs: null } : clock, right: { nightMs: null, dawnMs: null } },
    sides: { left, right: { ...left, inBedMs: inMs + 12 * min, onsetMs: onsetMs + 20 * min, nightAtMs: onsetMs + 30 * min, stretches: [[onsetMs + 20 * min, live ? null : wakeMs + 30 * min]] } },
    score: live ? [] : [row(errors[index]!), { ...row(errors[index]! + 3), side: 'right' as const }],
    variants: live ? {} : { 'still-15': { score: [row(errors[index]! + 5)] }, 'still-20': { score: [row(errors[index]! + 10)] }, 'move-only': { score: [row(errors[index]! - 4)] } },
  };
}

/** `sleepShadow`, tallied as logger/dashboard.py sleep_tally() does. */
function sleepShadow(heads: NightHead[]): SleepTally {
  const nights: TallyNight[] = [];
  const variants: Record<string, TallyNight[]> = {};
  const row = (night: string, sc: NonNullable<NightSleep['score']>[number]): TallyNight => ({
    night,
    side: sc.side,
    onsetErrorMin: sc.onsetErrorMin,
    wakeErrorMin: sc.wakeErrorMin,
    within: !!sc.onsetWithinLimit,
  });
  for (const h of heads) {
    for (const sc of h.sleep?.score ?? []) nights.push(row(h.night, sc));
    for (const [name, v] of Object.entries(h.sleep?.variants ?? {})) for (const sc of v.score ?? []) (variants[name] ??= []).push(row(h.night, sc));
  }
  const count = (ns: TallyNight[]) => ({ scored: ns.length, within: ns.filter((n) => n.within).length, nights: ns });
  return { ...count(nights.slice(0, 14)), needed: 12, of: 14, limitMin: 10, variants: Object.fromEntries(Object.entries(variants).map(([k, ns]) => [k, count(ns.slice(0, 14))])) };
}

function head(s: NightSummary): NightHead {
  const { series: _series, gapsLog: _gapsLog, ...rest } = s;
  return { ...rest, gapCount: s.coverage.gaps.length };
}

const cache = new Map<string, NightSummary>();
function nightSummary(day: string): NightSummary | undefined {
  const index = nightKeys().indexOf(day);
  if (index < 0) return undefined;
  if (!cache.has(day)) cache.set(day, summary(day, index));
  return cache.get(day);
}

function status(): LoggerStatus {
  const now = Date.now();
  return {
    nowMs: now,
    timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
    revision: 'cfeb8be',
    recording: true,
    health: {
      ok: true,
      problems: [],
      lastRecordAgeSeconds: 1.2,
      rawConnected: true,
      eventsConnected: true,
      eventsLineAgeSeconds: 6,
      staleAfterSeconds: 120,
      freeBytes: 112e9,
      minFreeBytes: 5e9,
      uptimeSeconds: 3.2 * 86400,
      gapsSinceStart: 2,
      lastError: null,
      hubArchive: { lastError: null, sessions: now / 1000 - 400 },
      eightSleep: { enabled: false },
    },
    rawMBLastHour: 41.2,
    rawMBToday: 512.4,
    rawMBPerHourToday: 41.0,
    rawFiles: 412,
    rawBytesTotal: 9.6e9,
    recentGaps: [
      { ms: now - 26 * 3600000, text: 'raw: stream stalled, reconnected after 110 s' },
      { ms: now - 5 * 3600000, text: 'events: hub restarted (update), resumed' },
    ],
    lastMetricsDay: nightKeys()[2]!,
    lastEightSleepDay: null,
  };
}

function hub(): HubDiagnostics {
  return {
    loggerNowMs: Date.now(),
    adminEnabled: true,
    errors: {},
    clockOffsetMs: 180,
    checks: [
      { name: 'Hub', ok: true, value: '0.4.0, control mode', detail: null },
      { name: 'Bed controller (frank)', ok: true, value: 'Up', detail: 'heartbeat 2 s ago, connected' },
      { name: 'Sensor messages (NATS)', ok: true, value: 'Connected', detail: 'last 1 s ago' },
      { name: 'Water', ok: true, value: 'OK', detail: '82 %' },
      { name: 'Left sensors', ok: true, value: 'Good', detail: 'bed 30.8 °C, water 27.9 °C' },
      { name: 'Right sensors', ok: true, value: 'Good', detail: 'bed 25.1 °C, water 27.8 °C' },
      { name: 'Hub clock', ok: true, value: 'Trusted', detail: 'NTP synced' },
      { name: 'Base', ok: true, value: 'Connected', detail: null },
      { name: 'Speaker', ok: true, value: 'Connected', detail: null },
      { name: 'Room', ok: null, value: '21.4 °C', detail: '48 % humidity' },
    ],
  };
}

/** A release body as GitHub serves it (docs/releases/<version>.md): alert banner, bold, lists, links, code. */
const releaseNotes = `> [!NOTE]
> Drafted by my AI agent (a model), reviewed by me.

A stable release of the Bedussi hub.

- **Crash recovery:** the night's progress survives a hub crash or a Pod reboot. A level you changed by hand holds, Cool fast carries on, and a ringing or snoozed alarm rings again. Tested on a real bed ([notes](https://github.com/jasoncronje/bedussi/blob/main/docs/notes/crash-recovery.md)).
- **Alarms:** they vibrate until you stop them, up to 30 minutes, not for 3 minutes.
- **Security:** removing a device also ends its open live-state and raw-data streams at once.
- **Sturdier start:** frank's \`null\` heat level for the first ~25 s after a reboot no longer drops the whole status.
- **Profiles:** two profiles can't share a name, and tap gestures belong to each profile.

Install from a Mac with \`tools/hub/install.sh 0.4.1\`, or update from the app. See [Releases and updates](https://bedussi.app/docs/releases/).`;

const update: LoggerUpdateView = {
  adminEnabled: true,
  status: { version: '0.4.0', channel: 'stable', previous: '0.3.2', last: { result: 'installed', to: '0.4.0', atMs: Date.now() - 6 * 86400000 } },
  offer: {
    checkedMs: Date.now() - 3600000,
    channel: 'stable',
    release: { version: '0.4.1', newer: true, notes: releaseNotes, pageUrl: 'https://github.com/jasoncronje/bedussi/releases/tag/v0.4.1' },
    error: null,
  },
  job: { kind: null, step: null, running: false, error: null, result: null },
};

export function loggerFixture(path: string): unknown {
  if (path === '/api/status') return status();
  if (path === '/api/nights') {
    const nights = nightKeys().map((d) => head(nightSummary(d)!));
    return { timeZone: 'UTC', nights, sleepShadow: sleepShadow(nights) };
  }
  if (path.startsWith('/api/night/')) return nightSummary(path.slice('/api/night/'.length));
  if (path === '/api/hub') return hub();
  if (path.startsWith('/api/hub/update')) return update;
  return undefined;
}
