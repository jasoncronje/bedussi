// A full state object in the shape the hub serialises (crates/bedussi-hub
// src/state.rs, schedule.rs, occupancy.rs, speaker.rs), with the values from
// docs/API.md's example. `satisfies` makes the compiler check it against the
// types. Example ids only; no real data.

import type { HubState, SideState } from "../../src/index.js";

const side: SideState = {
  isOn: true,
  targetLevel: -20,
  currentLevel: -32,
  secondsRemaining: 43187,
  targetC: 24.6,
  waterC: 21.87,
  power: -0.17,
  bedC: { side: 25.79, out: 25.28, center: 25.83, inner: 25.65 },
  presence: { out: 991.0, center: 1226.0, inner: 1508.0, status: "good" },
};

export const PROFILE_ID = "6F1C2B3A-0000-4000-8000-00000000000A";
export const ALARM_ID = "6F1C2B3A-0000-4000-8000-0000000000A1";

export const state = {
  hub: { name: "eight-pod", version: "0.1.0", mode: "control" },
  limits: { minLevel: -100, maxLevel: 100 },
  left: side,
  right: { ...side, isOn: false, targetLevel: 10, secondsRemaining: 0 },
  water: { hasWater: true, isPriming: false, needsPriming: false, level: 0.81 },
  room: { ambientC: 24.97, humidityPct: 46.28 },
  frank: { up: true, connected: true, ledBrightness: 10 },
  base: { connected: true, head: 10.0, feet: 0.0, targetHead: 10.0, targetFeet: 0.0, isMoving: false, maxHead: 45.0, maxFeet: 20.0 },
  speaker: {
    connected: true,
    volume: 30,
    playingId: "ocean",
    stopsAtMs: 1796828259647,
    endel: false,
    soundscapes: [
      { id: "brown-noise", name: "Brown noise", symbol: "waveform" },
      { id: "ocean", name: "Ocean", symbol: "water.waves" },
      { id: "chimes", name: "Chimes", symbol: "bell" },
    ],
    alarmTones: [
      { id: "awaken", name: "Awaken", symbol: "sunrise" },
      { id: "custom-1a2b3c4d", name: "Birdsong", symbol: "music.note", custom: true },
    ],
  },
  accessories: { baseMs: 1796500000000, speakerMs: 1796500000000 },
  timeZone: "Europe/London",
  profiles: [
    {
      id: PROFILE_ID,
      name: "Alex",
      zone: "left",
      isPaused: false,
      isAway: false,
      night: {
        bedtime: { minutes: 1320 },
        bedtimeLevel: 0,
        nightLevel: -20,
        dawnLevel: 0,
        leadMinutes: 30,
        nightAfterMinutes: 60,
        dawnAfterMinutes: 240,
        offAfterAlarmMinutes: 30,
        fallbackMinutes: 600,
      },
      alarms: [
        {
          id: ALARM_ID,
          time: { minutes: 420 },
          weekdays: [2, 3, 4, 5, 6],
          isEnabled: true,
          vibrates: true,
          vibrationIntensity: 50,
          vibrationPattern: "rise",
          thermalWakeMinutes: 20,
          thermalWakeLevel: 30,
          soundID: "awaken",
          soundVolume: 60,
        },
      ],
      base: { movesAtBedtime: true, bedtimePresetID: "BED00000-0000-4000-8000-000000000002", flatAfterAlarm: true },
      taps: { double: { type: "stopAlarm" }, triple: { type: "warmer", steps: 1 }, quad: null },
      audio: { playsAtBedtime: false, soundID: null, minutes: 30 },
    },
  ],
  profileConflicts: [],
  coolFastUntilMs: [null, null],
  clock: { trusted: true, reason: "ntp", ntpSynced: true, lastJumpMs: null, lastJumpAtMs: null },
  alarmRingingUntilMs: [1796853780000, null],
  nextAlarmsMs: [1796886000000, null],
  alarms: [{ id: ALARM_ID, sides: ["left"], startedAtMs: 1796853600000, ringingUntilMs: 1796853780000, snoozedUntilMs: null }],
  taps: {
    left: { double: { type: "stopAlarm" }, triple: null, quad: null },
    right: { double: { type: "stopAlarm" }, triple: null, quad: { type: "snoozeAlarm", minutes: 9 } },
  },
  dailyPrime: {
    enabled: true,
    time: { minutes: 840 },
    last: { atMs: 1796853600000, date: "2026-12-09", outcome: "skipped", reason: "the left side is on" },
  },
  presets: [
    { id: "BED00000-0000-4000-8000-000000000001", name: "Flat", head: 0.0, feet: 0.0, symbol: "bed.double.fill" },
    { id: "BED00000-0000-4000-8000-000000000002", name: "Sleep", head: 8.0, feet: 4.0, symbol: "moon.fill" },
  ],
  nightStart: {
    mode: "shadow",
    earlyStarts: [{ profileId: PROFILE_ID, bedtimeMs: 1796877000000, startMs: 1796875220906, reason: "turnedOn" }],
  },
  profileStages: [{ stage: "alarm", profileId: PROFILE_ID, profileName: "Alex" }, null],
  presence: {
    uncalibrated: true,
    bedMode: "twoSleepers",
    bedModeSetting: "auto",
    left: {
      state: "in",
      why: "both",
      atMs: 1796853600000,
      capZ: 61.4,
      piezoRange: 24350.0,
      calibration: { takenAtMs: 1796810000000, manual: false, stale: false, bedC: 27.12 },
      lastRejected: null,
    },
    right: {
      state: "unknown",
      why: "noBaseline",
      atMs: 1796853600000,
      capZ: null,
      piezoRange: 3020.0,
      calibration: null,
      lastRejected: { atMs: 1796800000000, channel: "cen", movedStd: 4.2 },
    },
    sessions: { left: { inAt: 1796845200000, inBedMs: 8400000, exits: 0, inBedNow: true }, right: null, bed: null },
  },
  meta: { natsConnected: true, lastMessageMs: 1796786728488, frankHeartbeatMs: 1796786728487, changedMs: 1796786727984 },
} satisfies HubState;

/** A shadow-mode state just after start: what the hub serves before it has seen anything. */
export const emptyShadowState = {
  ...state,
  hub: { name: "eight-pod", version: "0.1.0", mode: "shadow" },
  left: {
    isOn: null, targetLevel: null, currentLevel: null, secondsRemaining: null, targetC: null, waterC: null, power: null,
    bedC: { side: null, out: null, center: null, inner: null },
    presence: { out: null, center: null, inner: null, status: null },
  },
  frank: { up: null, connected: null, ledBrightness: null },
  clock: null,
  profiles: [],
  alarms: [],
  profileStages: [null, null],
  alarmRingingUntilMs: [null, null],
  meta: { natsConnected: false, lastMessageMs: null, frankHeartbeatMs: null, changedMs: null },
} satisfies HubState;

/**
 * The bytes `/v1/events` sends (api.rs `events`): a state event on connect,
 * a keepalive after 15 s of quiet, then the next state.
 */
export function eventStreamText(states: HubState[], keepalives = 1): string {
  return states
    .map((s, i) => `event: state\ndata: ${JSON.stringify(s)}\n\n` + (i < states.length - 1 ? ": keepalive\n\n".repeat(keepalives) : ""))
    .join("");
}
