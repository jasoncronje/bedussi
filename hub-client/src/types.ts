// Types for the hub's /v1 API. Field names and enums follow the hub's Rust
// (crates/bedussi-hub, serde camelCase); docs/API.md describes them.
//
// Unix times are milliseconds (`...Ms`). Most state values are `null` until
// the hub has seen their source (within about 10 s of starting).

/** Unix time in milliseconds. */
export type UnixMs = number;

export type HubMode = "shadow" | "control";
export type Side = "left" | "right";
/** A command or profile target: one side or the whole bed. */
export type Zone = "left" | "right" | "both";
/** Whose session: a side, or one sleeper across the bed. */
export type Who = "left" | "right" | "bed";

// MARK: Health and pairing

/** `GET /v1/health` (no token). */
export interface HealthReply {
  ok: boolean;
  name: string;
  version: string;
  mode: HubMode;
}

/** `POST /v1/pair` body. `code` is the long (32 hex) or the short (6 digit) code. */
export interface PairRequest {
  code: string;
  /** 1 to 64 printable characters. */
  deviceName: string;
}

/** `POST /v1/pair` reply. */
export interface PairReply {
  deviceId: string;
  /** 64 hex characters. Send as `Authorization: Bearer <token>`. */
  token: string;
}

/** `POST /v1/pairing-codes` reply: a QR URL for another device. */
export interface PairingCodeReply {
  code: string;
  shortCode: string;
  expiresMs: UnixMs;
  /** `bedussi://pair?...`, see `parsePairingUrl`. */
  url: string;
}

// MARK: State

export interface HubInfo {
  name: string;
  version: string;
  mode: HubMode;
}

export interface Limits {
  minLevel: number;
  maxLevel: number;
}

export interface BedTemps {
  side: number | null;
  out: number | null;
  center: number | null;
  inner: number | null;
}

/** Raw capacitance readings (not calibrated presence; see `PresenceView`). */
export interface RawPresence {
  out: number | null;
  center: number | null;
  inner: number | null;
  status: string | null;
}

export interface SideState {
  isOn: boolean | null;
  /** -100..100. */
  targetLevel: number | null;
  currentLevel: number | null;
  /** Control mode only. */
  secondsRemaining: number | null;
  targetC: number | null;
  waterC: number | null;
  power: number | null;
  bedC: BedTemps;
  presence: RawPresence;
}

export interface WaterState {
  hasWater: boolean | null;
  isPriming: boolean | null;
  needsPriming: boolean | null;
  level: number | null;
}

export interface RoomState {
  ambientC: number | null;
  humidityPct: number | null;
}

export interface FrankState {
  up: boolean | null;
  /** `null` in shadow mode. */
  connected: boolean | null;
  ledBrightness: number | null;
}

/** The adjustable Base, in the Eight Sleep app's units (head 0-45, feet 0-20). */
export interface BaseState {
  connected: boolean | null;
  head: number | null;
  feet: number | null;
  targetHead: number | null;
  targetFeet: number | null;
  isMoving: boolean | null;
  maxHead: number;
  maxFeet: number;
}

export interface SoundInfo {
  id: string;
  name: string;
  /** An SF Symbol name; other platforms map it to their own icon. */
  symbol: string;
  /** Present (true) only for custom alarm tones. */
  custom?: boolean;
}

export interface SpeakerState {
  /** The Base's audio sink; `null` before the first check. */
  connected: boolean | null;
  /** 0-100. */
  volume: number;
  playingId: string | null;
  stopsAtMs: UnixMs | null;
  soundscapes: SoundInfo[];
  /** Experimental Endel soundscapes listed. */
  endel: boolean;
  alarmTones: SoundInfo[];
}

/** When the hub first heard from each optional accessory; `null` if never. */
export interface AccessoriesState {
  baseMs: UnixMs | null;
  speakerMs: UnixMs | null;
}

/** Minutes after local midnight. */
export interface TimeOfDay {
  minutes: number;
}

export interface BedtimeRoutine {
  id: string;
  name?: string;
  isEnabled?: boolean;
  /** Evening weekdays, 1 is Sunday. Times before noon fall on the next day. */
  weekdays: number[];
  bedtime: TimeOfDay;
  bedtimeLevel?: number;
  basePresetID?: string;
  audio?: { soundID: string; minutes: number };
}

export interface NightPlan {
  bedtime: TimeOfDay;
  bedtimeLevel: number;
  nightLevel: number;
  dawnLevel: number;
  leadMinutes: number;
  nightAfterMinutes: number;
  dawnAfterMinutes: number;
  offAfterAlarmMinutes: number;
  fallbackMinutes: number;
}

export type VibrationPattern = "double" | "rise";

export interface Alarm {
  id: string;
  time: TimeOfDay;
  /** 1 is Sunday. Empty means once. */
  weekdays: number[];
  isEnabled: boolean;
  /** Default true. */
  vibrates?: boolean;
  /** 1-100, default 50. */
  vibrationIntensity?: number;
  /** Unknown patterns become `rise`. Typed as string because the hub keeps what it was sent. */
  vibrationPattern?: VibrationPattern | (string & {});
  thermalWakeMinutes: number;
  thermalWakeLevel: number;
  /** A `speaker.alarmTones` or `speaker.soundscapes` id. Absent is silent. */
  soundID?: string;
  /** 0-100. Absent uses the speaker volume. */
  soundVolume?: number;
}

export interface BaseAutomation {
  movesAtBedtime?: boolean;
  bedtimePresetID?: string;
  flatAfterAlarm?: boolean;
}

/** Stored by the hub and returned as sent; the hub does not use it. */
export interface AudioAutomation {
  playsAtBedtime: boolean;
  soundID?: string | null;
  minutes: number;
}

export type TapGesture = "double" | "triple" | "quad";

export type TapAction =
  | { type: "warmer"; steps: number }
  | { type: "cooler"; steps: number }
  | { type: "stopAlarm" }
  | { type: "snoozeAlarm"; minutes: number };

/** What each gesture does while an alarm rings on the side: stop, snooze or null. */
export interface RingingTaps {
  double: TapAction | null;
  triple: TapAction | null;
  quad: TapAction | null;
}

export interface SideTaps {
  double: TapAction | null;
  triple: TapAction | null;
  quad: TapAction | null;
  /** Absent on an older hub. The hub's defaults: double snoozes 9 min, triple stops. */
  ringing?: RingingTaps;
}

export interface TapSettings {
  left: SideTaps;
  right: SideTaps;
}

/**
 * BedussiKit's `Profile`. The hub keeps fields it does not know and returns
 * them as sent, so round-trip the object you got rather than rebuilding it.
 */
export interface Profile {
  id: string;
  /** Echo the revision from the snapshot that the user edited. Omit for new profiles. */
  revision?: string;
  name: string;
  zone: Zone;
  isPaused: boolean;
  isAway: boolean;
  night: NightPlan;
  routines?: BedtimeRoutine[];
  alarms: Alarm[];
  /** A nap in progress ends here. */
  napEndsAt?: UnixMs;
  /** Absent: the profile never moves the Base. */
  base?: BaseAutomation;
  /** Absent on a save keeps the profile's own taps. */
  taps?: SideTaps;
  audio?: AudioAutomation;
}

export interface BasePreset {
  id: string;
  name: string;
  head: number;
  feet: number;
  symbol?: string;
}

export interface ProfileConflict {
  profileIds: [string, string];
  zone: Zone;
}

export type ClockReason = "ntp" | "unsynced" | "beforeBuild" | "beforeLastSeen" | "waitingForNtp";

export interface ClockView {
  trusted: boolean;
  reason: ClockReason;
  ntpSynced: boolean;
  /** The last jump's size; negative is back. */
  lastJumpMs: number | null;
  lastJumpAtMs: UnixMs | null;
}

export interface ActiveAlarm {
  /** A saved alarm ID or the temporary ID of a nap. */
  id: string;
  isNap?: boolean;
  profileId?: string;
  sides: Side[];
  startedAtMs: UnixMs | null;
  ringingUntilMs: UnixMs | null;
  snoozedUntilMs: UnixMs | null;
}

export type PrimeOutcome = "ran" | "skipped" | "failed";

export interface PrimeResult {
  atMs: UnixMs;
  /** Local date, YYYY-MM-DD. */
  date: string;
  outcome: PrimeOutcome;
  /** Absent when it ran. */
  reason?: string;
}

export interface DailyPrime {
  enabled: boolean;
  time: TimeOfDay;
  last: PrimeResult | null;
}

export type NightStartMode = "shadow" | "on";

export interface EarlyStart {
  profileId: string;
  bedtimeMs: UnixMs;
  startMs: UnixMs;
  reason: "turnedOn" | "inBed";
}

export interface NightStart {
  mode: NightStartMode;
  earlyStarts: EarlyStart[];
}

export type Stage = "bedtime" | "night" | "dawn" | "alarm" | "nap";

export interface RunningStage {
  stage: Stage;
  profileId: string;
  profileName: string;
}

export type BedMode = "twoSleepers" | "leftOnly" | "rightOnly" | "oneSleeper";
/** The bed-mode setting: `auto` reads the mode from the active profiles. */
export type BedModeSetting = "auto" | BedMode;
export type PresenceState = "in" | "out" | "unknown";
export type PresenceWhy = "both" | "neither" | "capOnly" | "piezoOnly" | "noBaseline" | "noCap" | "noPiezo";

export interface Calibration {
  takenAtMs: UnixMs;
  manual: boolean;
  /** Over 7 days old, still used. */
  stale: boolean;
  bedC: number | null;
}

export interface RejectedBaseline {
  atMs: UnixMs;
  channel: "out" | "cen" | "in";
  movedStd: number;
}

export interface PresenceSide {
  state: PresenceState;
  why: PresenceWhy;
  atMs: UnixMs | null;
  capZ: number | null;
  piezoRange: number | null;
  calibration: Calibration | null;
  lastRejected: RejectedBaseline | null;
}

export interface OpenSession {
  inAt: UnixMs;
  inBedMs: number;
  exits: number;
  inBedNow: boolean;
}

/** Calibrated in-bed detection. Also the reply of `POST /v1/presence/calibrate`. */
export interface PresenceView {
  uncalibrated: boolean;
  /** The mode in use: the setting, or on `auto` what the profiles come to. */
  bedMode: BedMode;
  /**
   * The setting, changed with `PUT /v1/sessions/settings`. Absent on hubs
   * before 2026-12-11, which have no session settings, hand edits or rebuilds.
   */
  bedModeSetting?: BedModeSetting;
  left: PresenceSide;
  right: PresenceSide;
  sessions: { left: OpenSession | null; right: OpenSession | null; bed: OpenSession | null };
}

export interface StateMeta {
  natsConnected: boolean;
  lastMessageMs: UnixMs | null;
  frankHeartbeatMs: UnixMs | null;
  changedMs: UnixMs | null;
}

/** Left then right. */
export type PerSide<T> = [T, T];

/** `GET /v1/state`, and the `data` of each `state` event on `/v1/events`. */
export interface HubState {
  hub: HubInfo;
  limits: Limits;
  left: SideState;
  right: SideState;
  water: WaterState;
  room: RoomState;
  frank: FrankState;
  base: BaseState;
  speaker: SpeakerState;
  /** Optional hardware this bed has: seen once, it stays listed while away. */
  accessories: AccessoriesState;
  timeZone: string | null;
  profiles: Profile[];
  coolFastUntilMs: PerSide<UnixMs | null>;
  /** `null` in shadow mode (and until control mode first checks). */
  clock: ClockView | null;
  alarmRingingUntilMs: PerSide<UnixMs | null>;
  nextAlarmsMs: PerSide<UnixMs | null>;
  /** Ringing or snoozed alarms; previews are left out. */
  alarms: ActiveAlarm[];
  /** Occurrences skipped on every side of the profile. Older hubs omit this field. */
  skippedAlarms?: Array<{
    profileId: string;
    alarmId: string;
    fireMs: UnixMs;
    /** Bed time zone, 1 is Sunday. */
    weekday: number;
    /** Same weekday next week, or null for a one-time alarm. */
    nextWeekMs: UnixMs | null;
  }>;
  /** Tap actions for sides no unpaused profile has. */
  taps: TapSettings;
  dailyPrime: DailyPrime;
  presets: BasePreset[];
  profileConflicts: ProfileConflict[];
  nightStart: NightStart;
  profileStages: PerSide<RunningStage | null>;
  presence: PresenceView;
  meta: StateMeta;
}

// MARK: Commands (POST /v1/commands)

export interface PreviewAlarmFields {
  vibrates?: boolean;
  vibrationIntensity?: number;
  vibrationPattern?: VibrationPattern;
  soundID?: string;
  soundVolume?: number;
  /** 3-180, default 10. */
  seconds?: number;
}

/**
 * One command. Direct control (setLevel, setPower, prime, alarms, LED, Cool
 * fast, naps) answers 409 in shadow mode; Base, speaker and schedule commands
 * work in either mode.
 */
export type HubCommand =
  | { type: "setLevel"; zone: Zone; level: number }
  | { type: "setPower"; zone: Zone; isOn: boolean }
  | { type: "prime" }
  | { type: "stopAlarm"; alarmId?: string }
  | { type: "snoozeAlarm"; alarmId: string; minutes?: number }
  | ({ type: "previewAlarm"; zone: Zone } & PreviewAlarmFields)
  | { type: "setLedBrightness"; level: number }
  | { type: "moveBase"; head: number; feet: number }
  | { type: "setVolume"; volume: number }
  | { type: "playSound"; id: string; minutes?: number }
  | { type: "stopSound" }
  | { type: "setEndel"; enabled: boolean }
  | { type: "coolFast"; zone: Zone; minutes: number }
  | { type: "saveProfile"; profile: Profile }
  | { type: "claimProfile"; profile: Profile; conflicts: { id: string; revision: string }[] }
  | { type: "deleteProfile"; id: string }
  | { type: "savePreset"; preset: BasePreset }
  | { type: "deletePreset"; id: string }
  | { type: "startNap"; profileId: string; minutes: number }
  | { type: "cancelNap"; profileId: string }
  | { type: "setTapAction"; zone: Zone; gesture: TapGesture; action?: TapAction | null }
  | { type: "setTimeZone"; timeZone: string }
  | { type: "setDailyPrime"; enabled: boolean; time: TimeOfDay }
  | { type: "setNightStart"; mode: NightStartMode };

export type HubCommandType = HubCommand["type"];

export interface OkReply {
  ok: true;
}

// MARK: Sounds

export interface SoundReply {
  sound: SoundInfo & { custom: true };
}

// MARK: Presence labels

export interface NewPresenceLabel {
  side: Side;
  state: "in" | "out";
  /** Default now on the hub's clock; at most 30 days back. */
  atMs?: UnixMs;
}

export interface PresenceLabel {
  id: number;
  side: Side;
  state: "in" | "out";
  atMs: UnixMs;
  /** The paired device that made it. */
  device: string;
}

export interface PresenceLabelsQuery {
  /** Default 100, at most 1000. */
  limit?: number;
  sinceMs?: UnixMs;
}

// MARK: Storage

export interface StorageReply {
  retentionDays: number;
  stats: { buckets: number; oldestMs: UnixMs | null; newestMs: UnixMs | null; fileBytes: number };
  /** How worn the hub's eMMC is. Null where no chip reports it; absent on hubs before 0.4. */
  flash?: FlashHealth | null;
}

/** The eMMC's own wear gauges (docs/API.md, `GET /v1/storage`). */
export interface FlashHealth {
  device: string;
  name: string | null;
  maker: string | null;
  /** Month made, `YYYY-MM`. */
  made: string | null;
  sizeBytes: number;
  /** 10% steps: 1..10 used up to that many tenths of rated life, 11 past it. */
  lifeA: number | null;
  lifeB: number | null;
  /** Spare blocks: 1 normal, 2 warning, 3 urgent. */
  preEol: number | null;
  /** The worse of lifeA and lifeB. */
  wearStep: number | null;
  level: 'good' | 'aging' | 'worn';
  /** Since the hub booted. */
  writtenBytes: number;
  uptimeSecs: number;
  writesPerDay: number | null;
}

// MARK: Sessions and metrics

export interface Stat {
  avg: number;
  low: number;
  high: number;
  coverage: number;
}

export interface SessionSummary {
  hr: Stat | null;
  br: Stat | null;
  hrv: Stat | null;
  /** °C. */
  bedTemp: Stat | null;
  windows: number;
}

export type SessionKind = "night" | "nap";

/** A session's kind and times before its first hand edit. */
export interface SessionOriginal {
  kind: SessionKind;
  inMs: UnixMs;
  outMs: UnixMs;
}

export interface Session {
  id: number;
  who: Who;
  kind: SessionKind;
  /** Wake date, YYYY-MM-DD, in the bed's time zone. */
  date: string;
  inMs: UnixMs;
  outMs: UnixMs;
  inBedMs: number;
  exits: number;
  exitMs: number;
  unknownMs: number;
  dataGap: boolean;
  stretches: Array<[UnixMs, UnixMs]>;
  summary: SessionSummary;
  /** `hub` or `free-sleep`. */
  source: "hub" | "free-sleep" | (string & {});
  /** A hand edit changed its kind or a time. Absent on hubs before 2026-12-11, like the next two. */
  edited?: boolean;
  /** Deleted by hand: kept on the hub, left out of `GET /v1/sessions` unless `deleted` is asked for. */
  deleted?: boolean;
  /** `null` on a session nobody edited. */
  original?: SessionOriginal | null;
  uncalibrated: boolean;
}

/**
 * `PATCH /v1/sessions/<id>`: any of these, at least one. `outMs` must be
 * after `inMs` and at most 36 h later; a time that overlaps another session
 * of the same `who` is 409. `deleted: false` brings a deleted session back
 * (409 when another has taken its time); a deleted session takes no other
 * edit until then.
 */
export interface SessionEdit {
  kind?: SessionKind;
  inMs?: UnixMs;
  outMs?: UnixMs;
  deleted?: boolean;
}

/** What happens to closed sessions when a rule changes. */
export type OnSettingsChange = "forwardOnly" | "rebuild";

/** The session rules, one set for the whole bed (docs/SESSIONS.md). */
export interface SessionSettings {
  /** Shortest session kept: 1 to 1440. */
  shortestMinutes: number;
  /** Time in bed that makes a night: 1 to 1440, not under `shortestMinutes`. */
  nightMinutes: number;
  /** Longest exit that can join a night: 15 to 720. */
  longExitMinutes: number;
  onChange: OnSettingsChange;
}

/** How a rebuild went. */
export interface RebuildRun {
  reason: "settings" | "manual" | "hindsight" | (string & {});
  /** When it started. */
  atMs: UnixMs;
  /** The time it covered. */
  fromMs: UnixMs;
  toMs: UnixMs;
  added: number;
  changed: number;
  removed: number;
  unchanged: number;
  /** Rebuilt sessions a protected one (edited, deleted, imported, begun earlier) held back. */
  protected: number;
  /** For example a side with no baseline yet, which rebuilds nothing. */
  error: string | null;
}

export interface RebuildStatus {
  running: boolean;
  /** How far back the hub keeps the 10 s data a rebuild reads. */
  retentionDays: number;
  /** The last rebuild since the hub started. */
  last: RebuildRun | null;
}

/** `GET` and `PUT /v1/sessions/settings`, and `POST /v1/sessions/rebuild`. */
export interface SessionSettingsReply {
  settings: SessionSettings;
  bedMode: BedModeSetting;
  /** What `auto` comes to now. */
  bedModeInUse: BedMode;
  rebuild: RebuildStatus;
}

/** `PUT /v1/sessions/settings`: only the fields sent change. */
export interface SessionSettingsChange extends Partial<SessionSettings> {
  bedMode?: BedModeSetting;
}

/** One side, one 10 s window (or one imported reading). */
export interface MetricPoint {
  side: Side;
  startMs: UnixMs;
  hr: number | null;
  hrQuality: number | null;
  br: number | null;
  brQuality: number | null;
  hrv: number | null;
  hrvQuality: number | null;
  /**
   * How much the sleeper moved in the window: the share of its seconds that
   * were movement seconds, 0 to 1. Absent on hubs before 2026-12-11.
   */
  movement?: number | null;
  /** Mean over the window, °C. */
  bedTemp: number | null;
}

export interface SessionsQuery {
  side?: Who;
  /** Wake dates, YYYY-MM-DD, inclusive. */
  from?: string;
  to?: string;
  /** Ends at or after. */
  fromMs?: UnixMs;
  /** Starts before. */
  toMs?: UnixMs;
  /** Default 100, at most 1000. */
  limit?: number;
  /** Include sessions deleted by hand. */
  deleted?: boolean;
}

export interface SessionReply {
  session: Session;
  /** `null` for an imported session. */
  windowSecs: number | null;
  points: MetricPoint[];
}

export interface MetricsQuery {
  fromMs: UnixMs;
  /** At most 36 h after `fromMs`. */
  toMs: UnixMs;
  side?: Side;
}

export interface MetricsReply {
  uncalibrated: true;
  windowSecs: number;
  points: MetricPoint[];
}

// MARK: MQTT

export interface MqttStatus {
  state: "off" | "connecting" | "connected" | "error";
  connectedSinceMs: UnixMs | null;
  lastError: string | null;
  lastErrorMs: UnixMs | null;
}

export interface MqttSettings {
  enabled: boolean;
  host: string;
  port: number;
  tls: boolean;
  username: string | null;
  hasPassword: boolean;
  hasCaCert: boolean;
  discoveryPrefix: string;
  baseTopic: string;
  status: MqttStatus;
}

/** `PUT /v1/mqtt`: only the fields sent change. `null` or `""` clears the clearable ones. */
export interface MqttChange {
  enabled?: boolean;
  host?: string;
  port?: number;
  tls?: boolean;
  username?: string | null;
  password?: string | null;
  caCert?: string | null;
  discoveryPrefix?: string;
}

// MARK: Devices

export interface DeviceInfo {
  id: string;
  name: string;
  createdMs: UnixMs;
  lastSeenMs: UnixMs | null;
}

export interface DevicesReply {
  devices: DeviceInfo[];
  /** The calling device's id. */
  you: string;
}

// MARK: Eight Sleep import

export type SeriesPoint = [UnixMs, number];

export interface ImportedNight {
  /** YYYY-MM-DD. */
  day: string;
  side?: Side | null;
  sessionId?: string | null;
  timeZone?: string | null;
  presenceStartMs: UnixMs;
  presenceEndMs: UnixMs;
  sleepStartMs?: UnixMs | null;
  sleepEndMs?: UnixMs | null;
  presenceSeconds?: number | null;
  sleepSeconds?: number | null;
  deepSeconds?: number | null;
  remSeconds?: number | null;
  lightSeconds?: number | null;
  awakeSeconds?: number | null;
  wasoSeconds?: number | null;
  score?: number | null;
  heartRate?: number | null;
  hrv?: number | null;
  breathingRate?: number | null;
  tossAndTurns?: number | null;
  snoreSeconds?: number | null;
  stages?: Array<{ stage: string; seconds: number }>;
  series?: {
    heartRate?: SeriesPoint[];
    hrv?: SeriesPoint[];
    breathingRate?: SeriesPoint[];
    bedTempC?: SeriesPoint[];
    roomTempC?: SeriesPoint[];
  };
}

export interface ImportRequest {
  profileId: string;
  /** At most 60. */
  nights: ImportedNight[];
}

export interface ImportSummary {
  nights: number;
  first: string | null;
  last: string | null;
}

export interface ImportsReply {
  /** Keyed by lower-case profile id. */
  profiles: Record<string, ImportSummary>;
}

export interface ImportedNightsQuery {
  /** Default 30, at most 400. */
  limit?: number;
  /** YYYY-MM-DD, to page back. */
  before?: string;
}

// MARK: Updates

export type UpdateChannel = "stable" | "nightly";
export type UpdateKind = "install" | "rollback";

export interface UpdatePackage {
  size: number;
  sha256: string;
  receivedMs: UnixMs;
}

export interface UpdatePending {
  kind: UpdateKind;
  from: string;
  to: string;
  startedMs: UnixMs;
  deadlineMs: UnixMs;
}

export interface UpdateLast {
  result: "installed" | "rolledBack";
  kind: UpdateKind;
  from: string;
  to: string;
  reason?: string;
  atMs: UnixMs;
}

export interface UpdateStatus {
  version: string;
  channel: UpdateChannel;
  target: string;
  previous: string | null;
  package: UpdatePackage | null;
  pending: UpdatePending | null;
  last: UpdateLast | null;
  keyIds: string[];
}

/** 202 reply of install and rollback. */
export interface UpdateSwitching {
  switching: true;
  kind: UpdateKind;
  from: string;
  to: string;
  deadlineMs: UnixMs;
}

/** A release's `manifest.json` (docs/RELEASES.md). Send it to install exactly as downloaded. */
export interface ReleaseManifest {
  schema: number;
  name: string;
  version: string;
  channel: UpdateChannel;
  target: string;
  file: string;
  size: number;
  sha256: string;
  commit: string;
  published: string;
  minAppVersion: string;
  notes?: string;
  keyId: string;
  signature: string;
}

// MARK: Admin

export interface LogsReply {
  lines: string[];
  journalError: string | null;
  version: string;
  mode: HubMode;
  startedMs: UnixMs;
  nowMs: UnixMs;
  frank: { up: boolean | null; connected: boolean | null; heartbeatMs: UnixMs | null };
}

export interface RestartReply {
  restarting: true;
  inSeconds: number;
}
