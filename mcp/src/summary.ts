// Compact, readable views of the hub's state for an assistant. The hub's own
// numbers are kept (levels -100..100, °C) and °F is added next to each °C.

import { alarmBelongsTo, type Alarm, type HubState, type Profile, type SideState, type SoundInfo, type TimeOfDay, type UnixMs } from "@bedussi/hub-client";

export const LEVEL_SCALE =
  "Levels run from -100 (coldest) to 100 (warmest), 0 neutral; the iOS app shows them divided by 10 (-10..+10). The hub clamps them to `limits`.";

const WEEKDAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"] as const;
export type WeekdayName = (typeof WEEKDAYS)[number];

export interface Temp {
  c: number;
  f: number;
}

const round1 = (n: number): number => Math.round(n * 10) / 10;

export function temp(c: number | null | undefined): Temp | null {
  return c == null || !Number.isFinite(c) ? null : { c: round1(c), f: round1((c * 9) / 5 + 32) };
}

/** "2026-12-10 07:00 Europe/London" in the bed's time zone (UTC when it has none). */
export function at(ms: UnixMs | null | undefined, timeZone: string | null): string | null {
  if (ms == null || !Number.isFinite(ms)) return null;
  const zone = timeZone ?? "UTC";
  try {
    const text = new Intl.DateTimeFormat("sv-SE", {
      timeZone: zone,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    }).format(new Date(ms));
    return `${text} ${zone}`;
  } catch {
    return new Date(ms).toISOString();
  }
}

export function clockTime(t: TimeOfDay | null | undefined): string | null {
  if (!t || !Number.isFinite(t.minutes)) return null;
  const m = ((Math.round(t.minutes) % 1440) + 1440) % 1440;
  return `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
}

/** "07:30" or "7:30" to minutes after midnight; null if not a time. */
export function parseClockTime(text: string): number | null {
  const m = /^(\d{1,2}):(\d{2})$/.exec(text.trim());
  if (!m) return null;
  const h = Number(m[1]);
  const min = Number(m[2]);
  return h < 24 && min < 60 ? h * 60 + min : null;
}

export function weekdayNames(days: number[]): WeekdayName[] {
  return [...days].sort((a, b) => a - b).flatMap((d) => (d >= 1 && d <= 7 ? [WEEKDAYS[d - 1]!] : []));
}

export function weekdayNumbers(names: readonly WeekdayName[]): number[] {
  return [...new Set(names.map((n) => WEEKDAYS.indexOf(n) + 1))].sort((a, b) => a - b);
}

export const WEEKDAY_NAMES = WEEKDAYS;

function soundName(state: HubState, id: string | null | undefined): string | null {
  if (!id) return null;
  const all: SoundInfo[] = [...(state.speaker?.soundscapes ?? []), ...(state.speaker?.alarmTones ?? [])];
  return all.find((s) => s.id === id)?.name ?? id;
}

function side(state: HubState, s: SideState, i: 0 | 1) {
  const tz = state.timeZone;
  const p = state.presence?.[i === 0 ? "left" : "right"];
  const stage = state.profileStages?.[i];
  return {
    power: s.isOn == null ? "unknown" : s.isOn ? "on" : "off",
    targetLevel: s.targetLevel,
    currentLevel: s.currentLevel,
    minutesUntilOff: s.secondsRemaining == null ? null : Math.round(s.secondsRemaining / 60),
    targetTemp: temp(s.targetC),
    waterTemp: temp(s.waterC),
    bedTemp: temp(s.bedC?.center ?? s.bedC?.side ?? null),
    inBed: p ? { state: p.state, why: p.why } : null,
    running: stage ? { stage: stage.stage, profile: stage.profileName } : null,
    coolFastUntil: at(state.coolFastUntilMs?.[i], tz),
    alarmRingingUntil: at(state.alarmRingingUntilMs?.[i], tz),
    nextAlarm: at(state.nextAlarmsMs?.[i], tz),
  };
}

/** `get_state`: both sides, water, room, alarms, Base and speaker. */
export function summarizeState(state: HubState) {
  const tz = state.timeZone;
  const base = state.base;
  const sp = state.speaker;
  return {
    hub: state.hub,
    note:
      state.hub?.mode === "shadow"
        ? "The hub is in shadow mode: Eight Sleep's software runs the bed, and temperature, power and alarm commands answer 409."
        : undefined,
    levelScale: LEVEL_SCALE,
    limits: state.limits,
    timeZone: tz,
    clockTrusted: state.clock ? state.clock.trusted : null,
    left: side(state, state.left, 0),
    right: side(state, state.right, 1),
    water: state.water,
    room: { temp: temp(state.room?.ambientC), humidityPct: state.room?.humidityPct == null ? null : round1(state.room.humidityPct) },
    activeAlarms: (state.alarms ?? []).map((a) => ({
      alarmId: a.id,
      profile: state.profiles?.find((p) => alarmBelongsTo(a, p))?.name ?? null,
      isNap: a.isNap,
      sides: a.sides,
      ringingUntil: at(a.ringingUntilMs, tz),
      snoozedUntil: at(a.snoozedUntilMs, tz),
    })),
    elevation: base
      ? {
          connected: base.connected,
          head: base.head,
          feet: base.feet,
          moving: base.isMoving,
          ...(base.isMoving ? { targetHead: base.targetHead, targetFeet: base.targetFeet } : {}),
          max: { head: base.maxHead, feet: base.maxFeet },
          presets: (state.presets ?? []).map((p) => p.name),
        }
      : null,
    audio: sp
      ? {
          connected: sp.connected,
          volume: sp.volume,
          playing: sp.playingId ? { id: sp.playingId, name: soundName(state, sp.playingId) } : null,
          stopsAt: at(sp.stopsAtMs, tz),
        }
      : null,
    profiles: (state.profiles ?? []).map((p) => ({ name: p.name, zone: p.zone, paused: p.isPaused, away: p.isAway })),
    hubChangedAt: at(state.meta?.changedMs, tz),
  };
}

function alarmView(state: HubState, a: Alarm) {
  return {
    alarmId: a.id,
    time: clockTime(a.time),
    days: a.weekdays?.length ? weekdayNames(a.weekdays) : "once",
    enabled: a.isEnabled,
    vibrates: a.vibrates ?? true,
    vibrationIntensity: a.vibrationIntensity ?? 50,
    sound: a.soundID ? soundName(state, a.soundID) : null,
    soundVolume: a.soundVolume ?? null,
    thermalWake: a.thermalWakeMinutes > 0 ? { minutesBefore: a.thermalWakeMinutes, level: a.thermalWakeLevel } : null,
  };
}

function bedtimeSchedule(state: HubState, profile: Profile) {
  const presetName = (id?: string | null) =>
    id ? (state.presets ?? []).find((preset) => preset.id.toLowerCase() === id.toLowerCase())?.name ?? id : null;
  if (profile.routines == null) {
    // Only pre-routine hubs use the profile-wide bedtime and Base settings.
    return {
      routines: null,
      bedtime: clockTime(profile.night?.bedtime),
      elevationAtBedtime: profile.base?.movesAtBedtime ? presetName(profile.base.bedtimePresetID) : null,
    };
  }

  const taken = new Set<number>();
  const routines = profile.routines.flatMap((routine) => {
    if (routine.isEnabled === false) return [];
    const evenings = weekdayNames([...new Set(routine.weekdays)].filter((day) => !taken.has(day)));
    if (!evenings.length) return [];
    for (const day of routine.weekdays) taken.add(day);
    const audio = routine.audio;
    return [{
      id: routine.id,
      name: routine.name || null,
      evenings,
      bedtime: clockTime(routine.bedtime),
      nextMorning: routine.bedtime.minutes < 720,
      bedtimeLevel: routine.bedtimeLevel ?? profile.night.bedtimeLevel,
      elevationAtBedtime: presetName(routine.basePresetID),
      audio: audio ? { sound: soundName(state, audio.soundID), minutes: audio.minutes ?? 30 } : null,
    }];
  });
  const first = routines[0];
  return {
    routines,
    bedtime: first && routines.every((r) => r.bedtime === first.bedtime) ? first.bedtime : null,
    elevationAtBedtime: first && routines.every((r) => r.elevationAtBedtime === first.elevationAtBedtime) ? first.elevationAtBedtime : null,
  };
}

/** `list_profiles`. */
export function summarizeProfiles(state: HubState) {
  const tz = state.timeZone;
  return {
    levelScale: LEVEL_SCALE,
    timeZone: tz,
    profiles: (state.profiles ?? []).map((p) => ({
      id: p.id,
      name: p.name,
      zone: p.zone,
      paused: p.isPaused,
      away: p.isAway,
      ...bedtimeSchedule(state, p),
      levels: p.night
        ? { bedtime: p.night.bedtimeLevel, night: p.night.nightLevel, dawn: p.night.dawnLevel }
        : null,
      alarms: (p.alarms ?? []).length,
      napEndsAt: at(p.napEndsAt, tz),
      flatAfterAlarm: p.base?.flatAfterAlarm ?? false,
    })),
    conflicts: state.profileConflicts ?? [],
  };
}

/** `list_alarms`: every profile's alarms, and what rings now. */
export function summarizeAlarms(state: HubState) {
  const tz = state.timeZone;
  return {
    timeZone: tz,
    alarms: (state.profiles ?? []).flatMap((p) =>
      (p.alarms ?? []).map((a) => ({ profile: p.name, profileId: p.id, zone: p.zone, profilePaused: p.isPaused, ...alarmView(state, a) })),
    ),
    next: { left: at(state.nextAlarmsMs?.[0], tz), right: at(state.nextAlarmsMs?.[1], tz) },
    active: summarizeState(state).activeAlarms,
  };
}

/** `list_sounds`. */
export function summarizeSounds(state: HubState) {
  const view = (s: SoundInfo) => ({ id: s.id, name: s.name, ...(s.custom ? { custom: true } : {}) });
  return {
    soundscapes: (state.speaker?.soundscapes ?? []).map(view),
    alarmTones: (state.speaker?.alarmTones ?? []).map(view),
    volume: state.speaker?.volume ?? null,
  };
}

/** `list_elevation_presets`. */
export function summarizePresets(state: HubState) {
  return {
    presets: (state.presets ?? []).map((p) => ({ id: p.id, name: p.name, head: p.head, feet: p.feet })),
    max: state.base ? { head: state.base.maxHead, feet: state.base.maxFeet } : null,
  };
}
