import type { ActiveAlarm, HubState, Profile } from "./types.js";

/** A nap has no saved alarm. Its owner stays the same through snoozes. */
export function alarmBelongsTo(active: ActiveAlarm, profile: Profile): boolean {
  if (active.isNap) return active.profileId?.toLowerCase() === profile.id.toLowerCase();
  const id = active.id.toLowerCase();
  return profile.alarms?.some((alarm) => alarm.id.toLowerCase() === id) ?? false;
}

/** A known partner's ring belongs on their phone. A ring with no owner still needs a targeted Stop. */
export function ringingAlarm(state: HubState, profile: Profile | null): ActiveAlarm | null {
  if (state.hub.mode !== "control") return null;
  const live = state.alarms.filter((a) => a.snoozedUntilMs === null && a.id.trim() && a.id.toLowerCase() !== "preview");
  const own = profile && live.find((alarm) => alarmBelongsTo(alarm, profile));
  return own ?? live.find((alarm) => !state.profiles.some((other) => alarmBelongsTo(alarm, other))) ?? null;
}
