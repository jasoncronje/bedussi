/**
 * A demo bed for development, in the hub's own shapes (copied from
 * hub-client/test/fixtures/state.ts and filled out like the iOS demo bed).
 * Example ids and names only; no real data.
 */

import type { HubState, ImportedNight, Profile, Session, SideState } from '@bedussi/hub-client';

const side: SideState = {
  isOn: true,
  targetLevel: 0,
  currentLevel: 0,
  secondsRemaining: 43187,
  targetC: 28.1,
  waterC: 27.9,
  power: -0.17,
  bedC: { side: 25.79, out: 25.28, center: 25.83, inner: 25.65 },
  presence: { out: 991.0, center: 1226.0, inner: 1508.0, status: 'good' },
};

export const ME_ID = '6F1C2B3A-0000-4000-8000-00000000000A';
export const PARTNER_ID = '6F1C2B3A-0000-4000-8000-00000000000B';
export const ALARM_ID = '6F1C2B3A-0000-4000-8000-0000000000A1';

const night = {
  bedtime: { minutes: 22 * 60 + 30 },
  bedtimeLevel: 0,
  nightLevel: -50,
  dawnLevel: 0,
  leadMinutes: 30,
  nightAfterMinutes: 60,
  dawnAfterMinutes: 240,
  offAfterAlarmMinutes: 30,
  fallbackMinutes: 600,
};

export const me: Profile = {
  id: ME_ID,
  revision: '1',
  name: 'Me',
  zone: 'left',
  isPaused: false,
  isAway: false,
  night,
  alarms: [
    {
      id: ALARM_ID,
      time: { minutes: 6 * 60 + 30 },
      weekdays: [2, 3, 4, 5, 6],
      isEnabled: true,
      vibrates: true,
      vibrationIntensity: 50,
      vibrationPattern: 'rise',
      thermalWakeMinutes: 20,
      thermalWakeLevel: 30,
      soundID: 'chimes',
      soundVolume: 60,
    },
  ],
  base: { movesAtBedtime: true, bedtimePresetID: 'BED00000-0000-4000-8000-000000000002', flatAfterAlarm: true },
  taps: { double: { type: 'stopAlarm' }, triple: { type: 'cooler', steps: 1 }, quad: null },
  audio: { playsAtBedtime: true, soundID: 'brown-noise', minutes: 30 },
};

export const partner: Profile = {
  ...me,
  id: PARTNER_ID,
  name: 'Partner',
  zone: 'right',
  night: { ...night, bedtimeLevel: 10, nightLevel: -10, dawnLevel: 10 },
  alarms: [
    { ...me.alarms[0]!, id: '6F1C2B3A-0000-4000-8000-0000000000B1', time: { minutes: 7 * 60 + 15 }, weekdays: [1, 2, 3, 4, 5, 6, 7] },
  ],
  taps: { double: { type: 'stopAlarm' }, triple: null, quad: null },
  audio: { playsAtBedtime: false, soundID: null, minutes: 30 },
};

export const demoState: HubState = {
  hub: { name: 'Demo bed', version: '0.4.0', mode: 'control' },
  limits: { minLevel: -100, maxLevel: 100 },
  left: side,
  right: { ...side, isOn: false, targetLevel: 10, currentLevel: 4, secondsRemaining: 0 },
  water: { hasWater: true, isPriming: false, needsPriming: false, level: 0.81 },
  room: { ambientC: 21.4, humidityPct: 46.28 },
  frank: { up: true, connected: true, ledBrightness: 10 },
  accessories: { baseMs: Date.now(), speakerMs: Date.now() },
  base: { connected: true, head: 0, feet: 0, targetHead: 0, targetFeet: 0, isMoving: false, maxHead: 45.0, maxFeet: 20.0 },
  speaker: {
    connected: true,
    volume: 30,
    playingId: null,
    stopsAtMs: null,
    endel: false,
    soundscapes: [
      { id: 'brown-noise', name: 'Brown noise', symbol: 'waveform' },
      { id: 'white-noise', name: 'White noise', symbol: 'waveform' },
      { id: 'rain', name: 'Rain', symbol: 'cloud.rain' },
      { id: 'ocean', name: 'Ocean', symbol: 'water.waves' },
      { id: 'chimes', name: 'Chimes', symbol: 'bell' },
    ],
    alarmTones: [
      { id: 'awaken', name: 'Awaken', symbol: 'sunrise' },
      { id: 'custom-1a2b3c4d', name: 'Birdsong', symbol: 'music.note', custom: true },
    ],
  },
  timeZone: 'Europe/London',
  profiles: [me, partner],
  profileConflicts: [],
  coolFastUntilMs: [null, null],
  clock: { trusted: true, reason: 'ntp', ntpSynced: true, lastJumpMs: null, lastJumpAtMs: null },
  alarmRingingUntilMs: [null, null],
  nextAlarmsMs: [null, null],
  alarms: [],
  taps: {
    left: { double: { type: 'stopAlarm' }, triple: null, quad: null },
    right: { double: { type: 'stopAlarm' }, triple: null, quad: { type: 'snoozeAlarm', minutes: 9 } },
  },
  dailyPrime: {
    enabled: true,
    time: { minutes: 840 },
    last: { atMs: Date.now() - 20 * 3600000, date: '2026-12-09', outcome: 'ran' },
  },
  presets: [
    { id: 'BED00000-0000-4000-8000-000000000001', name: 'Flat', head: 0, feet: 0, symbol: 'bed.double.fill' },
    { id: 'BED00000-0000-4000-8000-000000000002', name: 'Sleep', head: 8, feet: 4, symbol: 'moon.fill' },
    { id: 'BED00000-0000-4000-8000-000000000003', name: 'Relax', head: 25, feet: 20, symbol: 'sofa.fill' },
    { id: 'BED00000-0000-4000-8000-000000000004', name: 'Read', head: 45, feet: 10, symbol: 'book.fill' },
  ],
  nightStart: { mode: 'shadow', earlyStarts: [] },
  profileStages: [null, null],
  presence: {
    uncalibrated: true,
    bedMode: 'twoSleepers',
    bedModeSetting: 'auto',
    left: { state: 'out', why: 'neither', atMs: Date.now(), capZ: 1.2, piezoRange: 300, calibration: null, lastRejected: null },
    right: { state: 'out', why: 'neither', atMs: Date.now(), capZ: 0.8, piezoRange: 280, calibration: null, lastRejected: null },
    sessions: { left: null, right: null, bed: null },
  },
  meta: { natsConnected: true, lastMessageMs: Date.now(), frankHeartbeatMs: Date.now(), changedMs: Date.now() },
};

/** A week of nights for the Sleep tab. */
export function demoSessions(side: 'left' | 'right' | 'bed'): Session[] {
  const out: Session[] = [];
  const today = new Date();
  for (let i = 6; i >= 0; i--) {
    // Two mornings the hub didn't record: Eight Sleep's imported nights fill them.
    if (i === 3 || i === 4) continue;
    const wake = new Date(today);
    wake.setDate(today.getDate() - i);
    wake.setHours(6, 40 + ((i * 7) % 25), 0, 0);
    const inBed = new Date(wake);
    inBed.setDate(wake.getDate() - 1);
    inBed.setHours(22, 50 + ((i * 11) % 50), 0, 0);
    const inBedMs = wake.getTime() - inBed.getTime();
    out.push({
      id: 100 + i,
      who: side,
      kind: 'night',
      date: wake.toISOString().slice(0, 10),
      inMs: inBed.getTime(),
      outMs: wake.getTime(),
      inBedMs,
      exits: i % 3,
      exitMs: 0,
      unknownMs: 0,
      dataGap: false,
      stretches: [[inBed.getTime(), wake.getTime()]],
      summary: {
        hr: { avg: 58 + (i % 4), low: 51, high: 72, coverage: 0.9 },
        br: { avg: 12 + (i % 3) * 0.4, low: 10, high: 16, coverage: 0.9 },
        hrv: { avg: 62 + i, low: 30, high: 90, coverage: 0.7 },
        bedTemp: { avg: 31.2 + (i % 2) * 0.6, low: 28, high: 33, coverage: 0.95 },
        windows: 2600,
      },
      source: 'hub',
      uncalibrated: true,
    });
  }
  return out;
}

/**
 * Every session the pretend hub holds, as its table would: a week of nights
 * on each side (ids 100 up on the left, 200 up on the right), an afternoon
 * nap, a night someone fixed by hand and a nap someone deleted.
 */
export function demoAllSessions(): Session[] {
  const left = demoSessions('left').map((s) => ({ ...s, edited: false, deleted: false, original: null }));
  const right = demoSessions('right').map((s) => ({ ...s, id: s.id + 100, inMs: s.inMs + 25 * 60000, outMs: s.outMs + 35 * 60000, edited: false, deleted: false, original: null }));
  const nap = (id: number, who: 'left' | 'right', daysAgo: number, hour: number, minutes: number): Session => {
    const start = new Date();
    start.setDate(start.getDate() - daysAgo);
    start.setHours(hour, 10, 0, 0);
    const inMs = start.getTime();
    const outMs = inMs + minutes * 60000;
    return {
      ...left[0]!,
      id,
      who,
      kind: 'nap',
      date: new Date(outMs).toISOString().slice(0, 10),
      inMs,
      outMs,
      inBedMs: outMs - inMs,
      exits: 0,
      stretches: [[inMs, outMs]],
      summary: { ...left[0]!.summary, windows: minutes * 6 },
    };
  };
  // Last night on the left was fixed by hand: the bed had it start 40 minutes earlier (reading in bed).
  const last = left[left.length - 1]!;
  const lateMs = 40 * 60000;
  const fixed: Session = {
    ...last,
    inMs: last.inMs + lateMs,
    inBedMs: last.inBedMs - lateMs,
    stretches: [[last.inMs + lateMs, last.outMs]],
    edited: true,
    original: { kind: 'night', inMs: last.inMs, outMs: last.outMs },
  };
  return [
    ...left.slice(0, -1),
    fixed,
    ...right,
    nap(301, 'left', 1, 14, 40),
    nap(302, 'right', 2, 15, 25),
    { ...nap(303, 'left', 3, 19, 20), deleted: true },
  ];
}

/**
 * Nights imported from Eight Sleep for a profile (GET /v1/imports/eight-sleep/<id>),
 * most recent first: three weeks up to last night, so most of the week
 * overlaps the hub's own nights above (those win), two fill the mornings
 * the hub missed and the rest are Eight Sleep's alone.
 */
export function demoImportedNights(profileId: string): ImportedNight[] {
  const out: ImportedNight[] = [];
  const today = new Date();
  const seed = profileId.length;
  for (let i = 1; i <= 24; i++) {
    const evening = new Date(today);
    evening.setDate(today.getDate() - i);
    const start = new Date(evening);
    start.setHours(22, 35 + ((i * 13 + seed) % 50), 0, 0);
    const end = new Date(evening);
    end.setDate(evening.getDate() + 1);
    end.setHours(6, 20 + ((i * 17) % 45), 0, 0);
    const presence = (end.getTime() - start.getTime()) / 1000;
    const awake = 1500 + ((i * 37) % 1800);
    const sleep = presence - awake;
    const deep = Math.round(sleep * 0.19);
    const rem = Math.round(sleep * 0.24);
    const light = sleep - deep - rem;
    const stages: { stage: string; seconds: number }[] = [{ stage: 'awake', seconds: 900 }];
    const cycle = sleep / 5;
    for (let c = 0; c < 5; c++) {
      stages.push({ stage: 'light', seconds: Math.round(cycle * 0.5) }, { stage: 'deep', seconds: Math.round(cycle * 0.22) }, { stage: 'rem', seconds: Math.round(cycle * 0.28) });
      if (c === 2) stages.push({ stage: 'awake', seconds: awake - 1200 });
    }
    stages.push({ stage: 'awake', seconds: 300 });
    const series = (stepMin: number, f: (x: number) => number) => {
      const points: [number, number][] = [];
      for (let t = start.getTime(); t <= end.getTime(); t += stepMin * 60000) {
        const x = (t - start.getTime()) / (end.getTime() - start.getTime());
        points.push([t, Math.round(f(x) * 10) / 10]);
      }
      return points;
    };
    const hr = 57 + (i % 5);
    out.push({
      day: `${end.getFullYear()}-${String(end.getMonth() + 1).padStart(2, '0')}-${String(end.getDate()).padStart(2, '0')}`,
      side: 'left',
      sessionId: `demo-${i}`,
      timeZone: 'Europe/London',
      presenceStartMs: start.getTime(),
      presenceEndMs: end.getTime(),
      sleepStartMs: start.getTime() + 900_000,
      sleepEndMs: end.getTime() - 300_000,
      presenceSeconds: presence,
      sleepSeconds: sleep,
      deepSeconds: deep,
      remSeconds: rem,
      lightSeconds: light,
      awakeSeconds: awake,
      wasoSeconds: awake - 1200,
      score: 72 + ((i * 7) % 24),
      heartRate: hr,
      hrv: 48 + ((i * 3) % 20),
      breathingRate: 13 + (i % 4) * 0.3,
      tossAndTurns: 20 + (i % 15),
      snoreSeconds: 0,
      stages,
      series: {
        heartRate: series(5, (x) => hr + 5 * Math.sin(x * 8 + i) - 4 * x),
        hrv: series(5, (x) => 50 + 14 * Math.sin(x * 6 + i)),
        breathingRate: series(60, (x) => 13 + Math.sin(x * 4)),
        bedTempC: series(30, (x) => 30.5 + 2 * Math.sin(x * 3)),
        roomTempC: series(60, () => 19.5),
      },
    });
  }
  return out;
}
