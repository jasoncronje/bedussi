/**
 * A demo bed for development, in the hub's own shapes (copied from
 * hub-client/test/fixtures/state.ts and filled out like the iOS demo bed).
 * Example ids and names only; no real data.
 */

import type { HubState, Profile, Session, SideState } from '@bedussi/hub-client';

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
