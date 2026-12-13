import type { ActiveAlarm, Profile } from "./types.js";

/** A nap has no saved alarm. Its owner stays the same through snoozes. */
export function alarmBelongsTo(active: ActiveAlarm, profile: Profile): boolean {
  if (active.isNap) return active.profileId?.toLowerCase() === profile.id.toLowerCase();
  const id = active.id.toLowerCase();
  return profile.alarms?.some((alarm) => alarm.id.toLowerCase() === id) ?? false;
}
