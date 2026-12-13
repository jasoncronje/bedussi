/**
 * What the screens work out from the hub's state, ported from BedussiKit
 * (Profile, NightPlan, Alarm, ProfileConflict, HubSnapshot, BasePreset).
 * The hub state is plain data; these read it the way the iOS app does.
 */

import type { Alarm, BasePreset, HubState, NightPlan, Profile, Side, SideState, Zone } from '@bedussi/hub-client';
import { Temporal } from '@js-temporal/polyfill';

import { dateAt } from '@/design/format';

export type NightPhase = 'bedtime' | 'night' | 'dawn';
export const nightPhases: NightPhase[] = ['bedtime', 'night', 'dawn'];
export const phaseNames: Record<NightPhase, string> = { bedtime: 'Bedtime', night: 'Night', dawn: 'Dawn' };

const phaseKey = { bedtime: 'bedtimeLevel', night: 'nightLevel', dawn: 'dawnLevel' } as const;

export function phaseLevel(night: NightPlan, phase: NightPhase): number {
  return night[phaseKey[phase]];
}

export function withPhaseLevel(night: NightPlan, phase: NightPhase, level: number): NightPlan {
  return { ...night, [phaseKey[phase]]: level };
}

/** The phase `minutes` after bedtime. Negative minutes are the lead-in. */
export function phaseAt(night: NightPlan, minutes: number): NightPhase {
  if (minutes < night.nightAfterMinutes) return 'bedtime';
  return minutes < night.nightAfterMinutes + night.dawnAfterMinutes ? 'night' : 'dawn';
}

const addDays = (date: Date, days: number) => {
  const d = new Date(date);
  d.setDate(d.getDate() + days);
  return d;
};

export function bedDay(now: Date, timeZone?: string | null) {
  if (!timeZone) return null;
  try {
    return Temporal.Instant.fromEpochMilliseconds(now.getTime()).toZonedDateTimeISO(timeZone).toPlainDate();
  } catch {
    // Older hubs and zones unknown to this device use the local clock.
    return null;
  }
}

/** Match the hub's civil time, including the first repeated hour and gaps at DST. */
export function bedAlarmDate(alarm: Alarm, day: Temporal.PlainDate, timeZone: string): Date | null {
  if (alarm.weekdays.length && !alarm.weekdays.includes(day.dayOfWeek % 7 + 1)) return null;
  const minutes = alarm.time.minutes;
  const plainTime = { hour: Math.floor(minutes / 60), minute: minutes % 60 };
  return new Date(day.toZonedDateTime({ timeZone, plainTime }).epochMilliseconds);
}

/** The next time an alarm rings after `date`, or null when it is off. */
export function nextFireDate(alarm: Alarm, after: Date, timeZone?: string | null): Date | null {
  if (!alarm.isEnabled) return null;
  const day = bedDay(after, timeZone);
  for (let offset = 0; offset <= 7; offset++) {
    if (day && timeZone) {
      const date = bedAlarmDate(alarm, day.add({ days: offset }), timeZone);
      if (date && date > after) return date;
      continue;
    }
    const candidate = dateAt(alarm.time.minutes, addDays(after, offset));
    if (candidate <= after) continue;
    if (alarm.weekdays.length === 0 || alarm.weekdays.includes(candidate.getDay() + 1)) return candidate;
  }
  return null;
}

/** The next time any of this profile's alarms rings. */
export function nextAlarm(profile: Profile, after: Date, timeZone?: string | null): { alarm: Alarm; date: Date } | null {
  let best: { alarm: Alarm; date: Date } | null = null;
  for (const alarm of profile.alarms) {
    const date = nextFireDate(alarm, after, timeZone);
    if (date && (!best || date < best.date)) best = { alarm, date };
  }
  return best;
}

/** The bedtime of the night running at `now`, or null when no night is running. */
export function nightStart(profile: Profile, now: Date): Date | null {
  const night = profile.night;
  for (const offset of [0, 1, -1]) {
    const bedtime = dateAt(night.bedtime.minutes, addDays(now, offset));
    const start = bedtime.getTime() - night.leadMinutes * 60000;
    let end = bedtime.getTime() + night.fallbackMinutes * 60000;
    const alarm = nextAlarm(profile, bedtime)?.date;
    if (alarm && alarm.getTime() < bedtime.getTime() + 16 * 3600000) {
      end = alarm.getTime() + night.offAfterAlarmMinutes * 60000;
    }
    if (now.getTime() >= start && now.getTime() < end) return bedtime;
  }
  return null;
}

/** The phase and level the night asks for at `now`, or null when no night is running. */
export function target(profile: Profile, now: Date): { phase: NightPhase; level: number } | null {
  const bedtime = nightStart(profile, now);
  if (!bedtime) return null;
  const phase = phaseAt(profile.night, Math.floor((now.getTime() - bedtime.getTime()) / 60000));
  return { phase, level: phaseLevel(profile.night, phase) };
}

/** The bed acts for this profile only while it has its side and is not away. */
export function isRunning(profile: Profile): boolean {
  return !profile.isPaused && !profile.isAway;
}

// MARK: Sides

export function zoneSides(zone: Zone): Side[] {
  return zone === 'both' ? ['left', 'right'] : [zone];
}

/** The side whose state speaks for a zone: with the whole bed, the left. */
export function profileSide(zone: Zone): Side {
  return zone === 'right' ? 'right' : 'left';
}

/** The state shown for a zone. */
export function sideState(state: HubState, zone: Zone): SideState {
  return state[profileSide(zone)];
}

/** Where both profiles would run if both were active. */
export function sharedZone(a: Profile, b: Profile): Zone | null {
  const theirs = new Set(zoneSides(b.zone));
  const shared = zoneSides(a.zone).filter((s) => theirs.has(s));
  if (shared.length === 2) return 'both';
  return shared[0] ?? null;
}

export function conflicts(a: Profile, b: Profile): boolean {
  return a.id !== b.id && !a.isPaused && !b.isPaused && sharedZone(a, b) !== null;
}

/** The active profiles `profile` would share a side with if it were active. */
export function blockers(state: HubState, profile: Profile): Profile[] {
  const active = { ...profile, isPaused: false };
  return state.profiles.filter((p) => conflicts(active, p));
}

/** The other profile in a clash the hub holds with `profile`, if any. */
export function conflictingProfile(state: HubState, profile: Profile): Profile | null {
  if (profile.isPaused) return null;
  return state.profiles.find((p) => conflicts(profile, p)) ?? null;
}

// MARK: Sounds and presets

export function soundName(state: HubState, id: string | null | undefined): string | null {
  if (!id) return null;
  return [...state.speaker.alarmTones, ...state.speaker.soundscapes].find((s) => s.id === id)?.name ?? null;
}

/** The preset the Base is at or moving to, if any. */
export function currentPreset(state: HubState): BasePreset | null {
  return state.presets.find((p) => p.head === state.base.targetHead && p.feet === state.base.targetFeet) ?? null;
}

const builtInSymbols: Record<string, string> = {
  flat: 'bed.double.fill',
  sleep: 'moon.fill',
  relax: 'sofa.fill',
  read: 'book.fill',
};

/** The SF Symbol a preset shows: its own, or what its name suggests. */
export function presetSymbol(preset: BasePreset): string {
  return preset.symbol ?? builtInSymbols[preset.name.toLowerCase()] ?? 'bookmark.fill';
}

/** Whether the hub can drive the bed now: control mode and live. */
export function canControlHub(state: HubState | null, connection: string): boolean {
  return !!state && state.hub.mode === 'control' && connection === 'live';
}
