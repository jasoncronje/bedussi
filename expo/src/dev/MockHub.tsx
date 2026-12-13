/**
 * Development only: a pretend hub behind useHub(), so every screen can be
 * seen filled in before pairing works. On with EXPO_PUBLIC_MOCK_HUB=1, off by
 * default. Commands change the pretend state the way the hub would; nothing
 * leaves the phone.
 *
 * EXPO_PUBLIC_MOCK_HUB values: `1` paired with the demo bed; `unpaired`
 * starts at onboarding; `paused` shows Partner paused on a taken side;
 * `snoozed` has Me's alarm snoozed; `signedOut` starts at the web sign-in
 * (any password but "wrong" signs in); `webOff` shows web control as off;
 * `oldHub` is a hub from before session settings, hand edits and rebuilds.
 */

import type {
  BedMode,
  BedModeSetting,
  HubClient,
  HubCommand,
  HubState,
  Profile,
  RebuildRun,
  ReleaseManifest,
  Session,
  SessionEdit,
  SessionSettings,
  SessionSettingsChange,
  SessionSettingsReply,
  UpdateChannel,
  UpdateKind,
  UpdateStatus,
} from '@bedussi/hub-client';
import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';

import { sha256Hex } from '@/components/hub/sha256';
import { isRunning, startLevel, zoneSides } from '@/components/model';
import { HubProvider, type HubConnection, type HubContextValue } from '@/hub/context';
import { SignInError } from '@/hub/webAuth';

import { ALARM_ID, demoAllSessions, demoImportedNights, demoState, partner } from './fixtures';

export const mockHub = process.env.EXPO_PUBLIC_MOCK_HUB ?? '';
export const isMockHub = mockHub !== '' && mockHub !== '0';

/** Lets onboarding offer the demo bed while the mock is on. */
const DemoContext = createContext<(() => void) | null>(null);
export const useDemoBed = () => useContext(DemoContext);

function initialState(): HubState {
  const now = Date.now();
  if (mockHub === 'paused') {
    return {
      ...demoState,
      profiles: demoState.profiles.map((p) => (p.id === partner.id ? { ...p, zone: 'left', isPaused: true } : p)),
    };
  }
  if (mockHub === 'snoozed') {
    return {
      ...demoState,
      left: { ...demoState.left, isOn: false },
      alarms: [{ id: ALARM_ID, sides: ['left'], startedAtMs: now - 60000, ringingUntilMs: null, snoozedUntilMs: now + 9 * 60000 }],
    };
  }
  if (mockHub === 'oldHub') {
    const { bedModeSetting: _, ...presence } = demoState.presence;
    return { ...demoState, presence };
  }
  return demoState;
}

const sides = (zone: 'left' | 'right' | 'both') => (zone === 'both' ? (['left', 'right'] as const) : ([zone] as const));

function apply(state: HubState, cmd: HubCommand): HubState {
  const next: HubState = { ...state };
  const editProfile = (id: string, edit: (p: Profile) => Profile) => {
    next.profiles = state.profiles.map((p) => (p.id === id ? edit(p) : p));
  };
  switch (cmd.type) {
    case 'setLevel':
      for (const s of sides(cmd.zone)) next[s] = { ...state[s], targetLevel: cmd.level, currentLevel: cmd.level };
      break;
    case 'setPower':
      for (const side of sides(cmd.zone)) {
        const profile = state.profiles.find((p) => isRunning(p) && zoneSides(p.zone).includes(side));
        const level = cmd.isOn && profile ? startLevel(profile, new Date()) : state[side].targetLevel;
        next[side] = { ...state[side], isOn: cmd.isOn, targetLevel: level };
      }
      break;
    case 'claimProfile':
    case 'saveProfile': {
      const owners = cmd.type === 'claimProfile' ? cmd.conflicts : [];
      const updated = (p: Profile) => ({ ...p, revision: String(Number(p.revision ?? 0) + 1) });
      next.profiles = state.profiles.map((p) => {
        if (p.id === cmd.profile.id) return updated(cmd.profile);
        if (owners.some((owner) => owner.id === p.id)) return updated({ ...p, isPaused: true });
        return p;
      });
      if (!state.profiles.some((p) => p.id === cmd.profile.id)) next.profiles.push(updated(cmd.profile));
      break;
    }
    case 'deleteProfile':
      next.profiles = state.profiles.filter((p) => p.id !== cmd.id);
      break;
    case 'moveBase':
      next.base = { ...state.base, head: cmd.head, feet: cmd.feet, targetHead: cmd.head, targetFeet: cmd.feet };
      break;
    case 'setVolume':
      next.speaker = { ...state.speaker, volume: cmd.volume };
      break;
    case 'playSound':
      next.speaker = { ...state.speaker, playingId: cmd.id, stopsAtMs: cmd.minutes ? Date.now() + cmd.minutes * 60000 : null };
      break;
    case 'stopSound':
      next.speaker = { ...state.speaker, playingId: null, stopsAtMs: null };
      break;
    case 'setEndel':
      next.speaker = { ...state.speaker, endel: cmd.enabled };
      break;
    case 'coolFast':
      next.coolFastUntilMs = state.coolFastUntilMs.map((v, i) =>
        sides(cmd.zone).includes(i === 0 ? 'left' : 'right') ? Date.now() + cmd.minutes * 60000 : v,
      ) as HubState['coolFastUntilMs'];
      break;
    case 'startNap':
      editProfile(cmd.profileId, (p) => ({ ...p, napEndsAt: Date.now() + cmd.minutes * 60000 }));
      break;
    case 'cancelNap':
      editProfile(cmd.profileId, (p) => {
        const { napEndsAt: _, ...rest } = p;
        return rest;
      });
      break;
    case 'stopAlarm':
      next.alarms = state.alarms.filter((a) => cmd.alarmId && a.id !== cmd.alarmId);
      break;
    case 'snoozeAlarm':
      next.alarms = state.alarms.map((a) => (a.id === cmd.alarmId ? { ...a, ringingUntilMs: null, snoozedUntilMs: Date.now() + (cmd.minutes ?? 9) * 60000 } : a));
      break;
    case 'savePreset': {
      const exists = state.presets.some((p) => p.id === cmd.preset.id);
      next.presets = exists ? state.presets.map((p) => (p.id === cmd.preset.id ? cmd.preset : p)) : [...state.presets, cmd.preset];
      break;
    }
    case 'deletePreset':
      next.presets = state.presets.filter((p) => p.id !== cmd.id);
      break;
    case 'setDailyPrime':
      next.dailyPrime = { ...state.dailyPrime, enabled: cmd.enabled, time: cmd.time };
      break;
    case 'setNightStart':
      next.nightStart = { ...state.nightStart, mode: cmd.mode };
      break;
    case 'setLedBrightness':
      next.frank = { ...state.frank, ledBrightness: cmd.level };
      break;
    case 'prime':
      next.water = { ...state.water, isPriming: true };
      break;
    default:
      break;
  }
  return next;
}

const pause = (ms = 250) => new Promise((resolve) => setTimeout(resolve, ms));

/** How long the pretend hub takes to switch versions. */
const switchMs = 4000;

/** A refusal shaped like hub-client's errors: a status and the hub's own reason. */
function refusal(status: number, detail: string): Error {
  return Object.assign(new Error(`hub answered ${status}: ${detail}`), { name: 'HubError', status, detail });
}

/** How long the pretend hub's rebuild takes. */
const rebuildMs = 2500;

/** Answers the HubClient routes the screens call, with demo data. */
function mockClient(onBedMode: (setting: BedModeSetting, inUse: BedMode) => void): HubClient {
  const now = Date.now();
  const old = mockHub === 'oldHub';
  const notThere = () => refusal(404, 'not found');

  // Sessions, their settings and the rebuild, kept the way the hub keeps them (docs/API.md).
  let all: Session[] = demoAllSessions();
  let rules: SessionSettings = { shortestMinutes: 15, nightMinutes: 180, longExitMinutes: 120, onChange: 'forwardOnly' };
  let bedMode: BedModeSetting = 'auto';
  let rebuildEndsMs: number | null = null;
  let pendingRun: RebuildRun | null = null;
  let lastRun: RebuildRun | null = null;
  const inUse = (): BedMode => (bedMode === 'auto' ? 'twoSleepers' : bedMode);
  const settingsView = (): SessionSettingsReply => {
    if (rebuildEndsMs !== null && rebuildEndsMs <= Date.now()) {
      rebuildEndsMs = null;
      lastRun = pendingRun;
    }
    return { settings: rules, bedMode, bedModeInUse: inUse(), rebuild: { running: rebuildEndsMs !== null, retentionDays: 30, last: lastRun } };
  };
  /** A rebuild leaves the hub's own unedited sessions to the rules; hand-edited and deleted ones are held back. */
  const startRebuild = (reason: 'settings' | 'manual') => {
    const own = all.filter((s) => !s.edited && !s.deleted);
    const dropped = own.filter((s) => s.inBedMs < rules.shortestMinutes * 60000);
    const flipped = own.filter((s) => !dropped.includes(s) && (s.inBedMs >= rules.nightMinutes * 60000 ? 'night' : 'nap') !== s.kind);
    all = all
      .filter((s) => !dropped.includes(s))
      .map((s) => (flipped.includes(s) ? { ...s, kind: s.kind === 'night' ? ('nap' as const) : ('night' as const) } : s));
    const at = Date.now();
    pendingRun = {
      reason,
      atMs: at,
      fromMs: at - 30 * 86400000,
      toMs: at,
      added: 0,
      changed: flipped.length,
      removed: dropped.length,
      unchanged: own.length - flipped.length - dropped.length,
      protected: all.filter((s) => s.edited || s.deleted).length,
      error: null,
    };
    rebuildEndsMs = at + rebuildMs;
  };
  const sessionAt = (id: number) => {
    const found = all.find((s) => s.id === id);
    if (!found) throw refusal(404, 'no such session');
    return found;
  };
  const clashes = (s: Session, inMs: number, outMs: number) => all.some((o) => o.id !== s.id && o.who === s.who && !o.deleted && o.inMs < outMs && inMs < o.outMs);
  const editSession = (id: number, edit: SessionEdit): Session => {
    let s = sessionAt(id);
    if (edit.deleted === true) {
      if (s.deleted) throw refusal(409, 'the session is already deleted');
      s = { ...s, deleted: true };
    } else {
      if (s.deleted && edit.deleted !== false) throw refusal(409, 'the session is deleted: bring it back first');
      if (edit.deleted === false) {
        if (clashes(s, s.inMs, s.outMs)) throw refusal(409, 'another session has taken its time');
        s = { ...s, deleted: false };
      }
      const inMs = edit.inMs ?? s.inMs;
      const outMs = edit.outMs ?? s.outMs;
      const kind = edit.kind ?? s.kind;
      if (outMs <= inMs || outMs - inMs > 36 * 3600000) throw refusal(400, 'outMs must be after inMs, at most 36 h later');
      if (inMs !== s.inMs || outMs !== s.outMs || kind !== s.kind) {
        if (clashes(s, inMs, outMs)) throw refusal(409, 'the time overlaps another session');
        const original = s.original ?? { kind: s.kind, inMs: s.inMs, outMs: s.outMs };
        const exitMs = Math.min(s.exitMs, Math.max(outMs - inMs - 60000, 0));
        s = { ...s, kind, inMs, outMs, inBedMs: outMs - inMs - exitMs, exitMs, stretches: [[inMs, outMs]], date: new Date(outMs).toISOString().slice(0, 10), edited: true, original };
      }
    }
    all = all.map((o) => (o.id === id ? s : o));
    return s;
  };

  let update: UpdateStatus = {
    version: '0.4.0',
    channel: 'stable',
    target: 'aarch64-unknown-linux-musl',
    previous: '0.3.2',
    package: null,
    pending: null,
    last: null,
    keyIds: ['demo'],
  };
  /** Starts a switch that finishes `switchMs` later, as the hub's restart does (DemoHubAdmin.swift). */
  const startSwitch = (kind: UpdateKind, to: string) => {
    if (update.pending) throw new Error('An update is already in progress.');
    const startedMs = Date.now();
    const pending = { kind, from: update.version, to, startedMs, deadlineMs: startedMs + switchMs };
    update = { ...update, pending, package: kind === 'install' ? null : update.package };
    return { switching: true as const, kind, from: pending.from, to, deadlineMs: pending.deadlineMs };
  };
  const labels: { id: number; side: 'left' | 'right'; state: 'in' | 'out'; atMs: number; device: string }[] = [];
  const client = {
    sessions: async (query: { side?: 'left' | 'right' | 'bed'; deleted?: boolean; limit?: number } = {}) => {
      await pause();
      // An old hub knows nothing of deleted sessions or the marks on them.
      const list = old ? all.filter((s) => !s.deleted).map(({ edited: _e, deleted: _d, original: _o, ...s }) => s as Session) : all;
      return list
        .filter((s) => (!query.side || s.who === query.side) && (query.deleted || !s.deleted))
        .sort((a, b) => b.outMs - a.outMs)
        .slice(0, query.limit ?? 100);
    },
    editSession: async (id: number, edit: SessionEdit) => {
      await pause();
      if (old) throw notThere();
      return editSession(id, edit);
    },
    deleteSession: async (id: number) => {
      await pause();
      if (old) throw notThere();
      return editSession(id, { deleted: true });
    },
    sessionSettings: async () => {
      await pause(150);
      if (old) throw notThere();
      return settingsView();
    },
    setSessionSettings: async (change: SessionSettingsChange) => {
      await pause();
      if (old) throw notThere();
      const { bedMode: mode, ...rest } = change;
      const next = { ...rules, ...rest };
      if (next.nightMinutes < next.shortestMinutes) throw refusal(400, 'the night cutoff must not be under the shortest session');
      const rulesChanged = next.shortestMinutes !== rules.shortestMinutes || next.nightMinutes !== rules.nightMinutes || next.longExitMinutes !== rules.longExitMinutes;
      rules = next;
      if (mode !== undefined && mode !== bedMode) {
        bedMode = mode;
        onBedMode(bedMode, inUse());
      }
      if (rulesChanged && rules.onChange === 'rebuild' && rebuildEndsMs === null) startRebuild('settings');
      return settingsView();
    },
    rebuildSessions: async () => {
      await pause();
      if (old) throw notThere();
      if (settingsView().rebuild.running) throw refusal(409, 'a rebuild is already running');
      startRebuild('manual');
      return settingsView();
    },
    session: async (id: number) => {
      await pause();
      const session = sessionAt(id);
      const points = [];
      for (let t = session.inMs; t < session.outMs; t += 10 * 60000) {
        const x = (t - session.inMs) / (session.outMs - session.inMs);
        // Restless while falling asleep and before getting up, a turn now and then between.
        const k = Math.round((t - session.inMs) / 600000);
        const turn = (k * 7919 + session.id * 31) % 11 === 0 ? 0.04 + ((k * 13) % 5) * 0.02 : 0;
        const edge = x < 0.06 ? 0.3 * (1 - x / 0.06) : x > 0.96 ? 0.25 * ((x - 0.96) / 0.04) : 0;
        points.push({
          side: 'left' as const,
          startMs: t,
          hr: 58 + 6 * Math.sin(x * 9) + 3 * Math.sin(x * 31),
          hrQuality: 1,
          br: 12 + Math.sin(x * 7),
          brQuality: 1,
          hrv: 60 + 15 * Math.sin(x * 5),
          hrvQuality: 1,
          movement: Math.round((turn + edge) * 100) / 100,
          bedTemp: 30 + 2 * Math.sin(x * 3),
        });
      }
      return { session, windowSecs: 600, points };
    },
    devices: async () => {
      await pause();
      return {
        you: 'device-1',
        devices: [
          { id: 'device-1', name: 'Android phone', createdMs: now - 9 * 86400000, lastSeenMs: now },
          { id: 'device-2', name: 'iPhone', createdMs: now - 30 * 86400000, lastSeenMs: now - 3600000 },
        ],
      };
    },
    removeDevice: async () => ({ ok: true }),
    logs: async () => {
      await pause();
      return {
        lines: Array.from({ length: 40 }, (_, i) => `Dec 10 0${Math.floor(i / 10)}:${String(i).padStart(2, '0')}:12 bedussi-hub[812]: INFO state: left level ${-20 + i} (demo log line ${i + 1})`),
        journalError: null,
        version: '0.4.0',
        mode: 'control',
        startedMs: now - 3 * 86400000,
        nowMs: now,
        frank: { up: true, connected: true, heartbeatMs: now },
      };
    },
    updateStatus: async () => {
      await pause();
      const pending = update.pending;
      if (pending && pending.deadlineMs <= Date.now()) {
        update = {
          ...update,
          version: pending.to,
          previous: pending.from,
          pending: null,
          last: { result: 'installed', kind: pending.kind, from: pending.from, to: pending.to, atMs: Date.now() },
        };
      }
      return update;
    },
    setUpdateChannel: async (channel: UpdateChannel) => {
      update = { ...update, channel };
      return client.updateStatus();
    },
    uploadUpdatePackage: async (binary: Uint8Array) => {
      await pause(600);
      const received = { size: binary.byteLength, sha256: await sha256Hex(binary), receivedMs: Date.now() };
      update = { ...update, package: received };
      return received;
    },
    installUpdate: async (manifest: string | ReleaseManifest) => {
      await pause();
      const m: ReleaseManifest = typeof manifest === 'string' ? JSON.parse(manifest) : manifest;
      if (!update.package || update.package.sha256 !== m.sha256.toLowerCase()) throw new Error('No package matches that manifest.');
      return startSwitch('install', m.version);
    },
    rollbackUpdate: async () => {
      await pause();
      if (!update.previous) throw new Error('No previous version to go back to.');
      return startSwitch('rollback', update.previous);
    },
    /** A pretend database: SQLite's 16-byte header and nothing else worth opening. */
    exportDatabase: async () => {
      await pause(400);
      const bytes = new Uint8Array(4096);
      bytes.set(Array.from('SQLite format 3\0', (c) => c.charCodeAt(0)));
      return new Response(bytes, { headers: { 'Content-Type': 'application/vnd.sqlite3' } });
    },
    storage: async () => ({
      retentionDays: 30,
      stats: { buckets: 2600, oldestMs: now - 30 * 86400000, newestMs: now, fileBytes: 48_000_000 },
      flash: {
        device: 'mmcblk0',
        name: 'PJ3032',
        maker: 'Kingston',
        made: '2024-03',
        sizeBytes: 10_418_651_136,
        lifeA: 1,
        lifeB: 3,
        preEol: 1,
        wearStep: 3,
        level: 'good' as const,
        writtenBytes: 783_437_824,
        uptimeSecs: 190_987,
        writesPerDay: 354_000_000,
      },
    }),
    createPairingCode: async () => ({ code: '0123456789abcdef0123456789abcdef', shortCode: '482913', expiresMs: now + 10 * 60000, url: 'bedussi://pair?demo=1' }),
    restart: async () => ({ restarting: true, inSeconds: 3 }),
    eightSleepImports: async () => ({ profiles: {} }),
    eightSleepNights: async (profileId: string, query: { limit?: number } = {}) => {
      await pause();
      return demoImportedNights(profileId).slice(0, query.limit ?? 30);
    },
    presenceLabels: async () => [...labels].reverse(),
    addPresenceLabel: async (label: { side: 'left' | 'right'; state: 'in' | 'out'; atMs?: number }) => {
      const made = { id: labels.length + 1, side: label.side, state: label.state, atMs: label.atMs ?? Date.now(), device: 'This phone' };
      labels.push(made);
      return made;
    },
    deletePresenceLabel: async (id: number) => {
      const index = labels.findIndex((l) => l.id === id);
      if (index < 0) throw new Error('No such label');
      return labels.splice(index, 1)[0];
    },
  };
  return client as unknown as HubClient;
}

export function MockHubProvider({ children }: { children: ReactNode }) {
  const [gate, setGate] = useState<'signedOut' | 'webOff' | null>(mockHub === 'signedOut' || mockHub === 'webOff' ? mockHub : null);
  const [state, setState] = useState<HubState | null>(mockHub === 'unpaired' || gate ? null : initialState);
  const connection: HubConnection = gate ?? (state ? 'live' : 'unpaired');
  const client = useMemo(
    () =>
      // A new bed mode shows in the state, as the hub's does within 10 s.
      mockClient((bedModeSetting, bedMode) =>
        setState((s) => (s ? { ...s, presence: { ...s.presence, bedModeSetting, bedMode, sessions: { left: null, right: null, bed: null } } } : s)),
      ),
    [],
  );
  const [sessionEnded, setSessionEnded] = useState(false);

  // Web: `bedussiEndSession()` in the console acts out the container ending
  // the session (a 401 from /v1 or /api), for the sign-in screen's note.
  useEffect(() => {
    const g = globalThis as { bedussiEndSession?: () => void };
    g.bedussiEndSession = () => {
      setState(null);
      setGate('signedOut');
      setSessionEnded(true);
    };
    return () => {
      delete g.bedussiEndSession;
    };
  }, []);

  const send = useCallback(async (cmd: HubCommand) => {
    await pause(120);
    setState((s) => (s ? apply(s, cmd) : s));
  }, []);

  const value = useMemo<HubContextValue>(
    () => ({
      state,
      connection,
      hubName: state?.hub.name ?? null,
      send,
      client: state ? client : null,
      async unpair() {
        setState(null);
      },
      async signIn(password: string) {
        await pause(400);
        if (password === 'wrong') throw new SignInError('wrong', "That's not the password. Try again.");
        setSessionEnded(false);
        setGate(null);
        setState(initialState());
      },
      async signOut() {
        setState(null);
        setSessionEnded(false);
        setGate('signedOut');
      },
      sessionEnded,
    }),
    [state, connection, send, client, sessionEnded],
  );

  const startDemo = useCallback(() => setState(initialState()), []);

  return (
    <DemoContext.Provider value={startDemo}>
      <HubProvider value={value}>{children}</HubProvider>
    </DemoContext.Provider>
  );
}
