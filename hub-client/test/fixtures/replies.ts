// Reply shapes from docs/API.md and the hub's Rust, scrubbed: documentation
// addresses (192.0.2.0/24), example names and ids.

import type {
  DevicesReply,
  HealthReply,
  LogsReply,
  MetricsReply,
  MqttSettings,
  PairingCodeReply,
  SessionReply,
  SessionSettingsReply,
  UpdateStatus,
  UpdateSwitching,
} from "../../src/index.js";

export const FP = "3f2a9c1d4b5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8";
export const CODE = "0123456789abcdef0123456789abcdef";
export const TOKEN = "ab".repeat(32);

export const health = { ok: true, name: "eight-pod", version: "0.1.0", mode: "shadow" } satisfies HealthReply;

export const pairingCode = {
  code: CODE,
  shortCode: "123456",
  expiresMs: 1796853600000,
  url: `bedussi://pair?host=192.0.2.50&port=8790&fp=${FP}&code=${CODE}&name=eight-pod`,
} satisfies PairingCodeReply;

export const devices = {
  devices: [
    { id: "d-1", name: "Phone A", createdMs: 1796800000000, lastSeenMs: 1796853600000 },
    { id: "d-2", name: "Tablet", createdMs: 1796810000000, lastSeenMs: null },
  ],
  you: "d-1",
} satisfies DevicesReply;

export const updateStatus = {
  version: "0.2.0",
  channel: "stable",
  target: "aarch64-unknown-linux-musl",
  previous: "0.1.0",
  package: { size: 4784360, sha256: "00".repeat(32), receivedMs: 1765300000000 },
  pending: { kind: "install", from: "0.1.0", to: "0.2.0", startedMs: 0, deadlineMs: 0 },
  last: { result: "rolledBack", kind: "install", from: "0.1.0", to: "0.2.0", reason: "did not come up", atMs: 0 },
  keyIds: ["6baf337a0aa36179"],
} satisfies UpdateStatus;

export const switching = {
  switching: true,
  kind: "install",
  from: "0.1.0",
  to: "0.2.0",
  deadlineMs: 1796853690000,
} satisfies UpdateSwitching;

export const mqtt = {
  enabled: true,
  host: "192.0.2.50",
  port: 1883,
  tls: false,
  username: "bedussi",
  hasPassword: true,
  hasCaCert: false,
  discoveryPrefix: "homeassistant",
  baseTopic: "bedussi/bedussi_0123456789ab",
  status: { state: "connected", connectedSinceMs: 1765177200000, lastError: null, lastErrorMs: null },
} satisfies MqttSettings;

export const session = {
  session: {
    id: 12,
    who: "left",
    kind: "night",
    date: "2026-12-09",
    inMs: 1796770800000,
    outMs: 1796799600000,
    inBedMs: 27360000,
    exits: 1,
    exitMs: 480000,
    unknownMs: 0,
    dataGap: false,
    stretches: [
      [1796770800000, 1796782200000],
      [1796782680000, 1796799600000],
    ],
    summary: {
      hr: { avg: 58.3, low: 54.0, high: 63.1, coverage: 0.92 },
      br: { avg: 14.1, low: 12.9, high: 15.4, coverage: 0.85 },
      hrv: { avg: 47.0, low: 31.2, high: 66.0, coverage: 0.8 },
      bedTemp: null,
      windows: 2742,
    },
    source: "hub",
    edited: false,
    deleted: false,
    original: null,
    uncalibrated: true,
  },
  windowSecs: 10,
  points: [
    { side: "left", startMs: 1796800000000, hr: 58.0, hrQuality: 0.71, br: 14.2, brQuality: 0.66, hrv: 48.0, hrvQuality: 0.82, movement: 0.1, bedTemp: 30.5 },
  ],
} satisfies SessionReply;

export const sessionSettings = {
  settings: { shortestMinutes: 15, nightMinutes: 180, longExitMinutes: 120, onChange: "forwardOnly" },
  bedMode: "auto",
  bedModeInUse: "twoSleepers",
  rebuild: {
    running: false,
    retentionDays: 30,
    last: {
      reason: "settings",
      atMs: 1796853600000,
      fromMs: 1794261600000,
      toMs: 1796853600000,
      added: 1,
      changed: 2,
      removed: 0,
      unchanged: 41,
      protected: 1,
      error: null,
    },
  },
} satisfies SessionSettingsReply;

export const metrics = { uncalibrated: true, windowSecs: 10, points: session.points } satisfies MetricsReply;

export const logs = {
  lines: ["2026-12-09T22:00:00+0000 pod bedussi-hub[1]: bedussi-hub: command SetLevel done"],
  journalError: null,
  version: "0.1.0",
  mode: "control",
  startedMs: 1796850000000,
  nowMs: 1796853600000,
  frank: { up: true, connected: true, heartbeatMs: 1796853599000 },
} satisfies LogsReply;
