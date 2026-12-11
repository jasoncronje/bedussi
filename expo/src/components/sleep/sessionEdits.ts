/**
 * The words and sums behind the session settings, hand edits and rebuilds
 * (docs/SESSIONS.md, docs/API.md "Session settings", "Hand edits",
 * "Rebuilds and hindsight"). No React here, so Node can test it.
 */

import type { BedMode, BedModeSetting, HubState, OnSettingsChange, RebuildRun, Session, SessionSettings } from '@bedussi/hub-client';

/**
 * Whether the hub has session settings, hand edits and rebuilds. Hubs from
 * 2026-12-11 on send `bedModeSetting` in the state; older ones lack the
 * routes, so the screens for them stay hidden.
 */
export function hasSessionEdits(state: Pick<HubState, 'presence'> | null | undefined): boolean {
  return state?.presence.bedModeSetting !== undefined;
}

// MARK: Durations and times

/** "15 min", "3 h", "2 h 30 min". */
export function spanText(minutes: number): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return h === 0 ? `${m} min` : m === 0 ? `${h} h` : `${h} h ${m} min`;
}

/** A length of time in ms as `spanText`, to the nearest minute. */
export const msText = (ms: number) => spanText(Math.round(ms / 60000));

const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });

/** "Tue 11:05 PM": enough to tell the evening from the morning after. */
export function dayClock(ms: number): string {
  return `${new Date(ms).toLocaleDateString(undefined, { weekday: 'short' })} ${clock(ms)}`;
}

/** "11:05 PM to 6:52 AM". */
export const clockSpan = (inMs: number, outMs: number) => `${clock(inMs)} to ${clock(outMs)}`;

/** Minutes after local midnight. */
export function minutesOfDay(ms: number): number {
  const d = new Date(ms);
  return d.getHours() * 60 + d.getMinutes();
}

/**
 * The moment nearest `oldMs` that reads `minutes` after midnight on the
 * clock. The time wheel picks a time of day only, so an in-bed time of
 * 23:40 moved to 00:10 lands half an hour later, not 23.5 hours earlier.
 */
export function nearestAt(oldMs: number, minutes: number): number {
  let best = oldMs;
  let gap = Infinity;
  for (const days of [-1, 0, 1]) {
    const d = new Date(oldMs);
    d.setDate(d.getDate() + days);
    d.setHours(Math.floor(minutes / 60), minutes % 60, 0, 0);
    const distance = Math.abs(d.getTime() - oldMs);
    if (distance < gap) {
      gap = distance;
      best = d.getTime();
    }
  }
  return best;
}

/** The hub's limit on a session's length. */
export const longestSessionMs = 36 * 3_600_000;

/** Why the hub would refuse these times, in the app's words, or null when they are fine. */
export function timesProblem(inMs: number, outMs: number): string | null {
  if (outMs <= inMs) return 'The time out of bed has to be after the time in bed.';
  if (outMs - inMs > longestSessionMs) return 'A session can be 36 hours long at most.';
  return null;
}

// MARK: Sessions

/** "Night" or "Nap". */
export const kindName = (kind: Session['kind']) => (kind === 'night' ? 'Night' : 'Nap');

/** "Left side", "Right side", "Whole bed". */
export const whoNames: Record<Session['who'], string> = { left: 'Left side', right: 'Right side', bed: 'Whole bed' };

/** "1 exit · 8 min out", or null for a session without exits. */
export function exitsText(session: Pick<Session, 'exits' | 'exitMs'>): string | null {
  if (session.exits === 0) return null;
  const count = session.exits === 1 ? '1 exit' : `${session.exits} exits`;
  return session.exitMs >= 60000 ? `${count} · ${msText(session.exitMs)} out` : count;
}

/** Newest first, by when they ended. */
export const newestFirst = (sessions: Session[]) => [...sessions].sort((a, b) => b.outMs - a.outMs || b.id - a.id);

/** Sessions grouped by the local day they ended (the wake date), newest day first. */
export function byWakeDay(sessions: Session[]): { day: number; sessions: Session[] }[] {
  const groups = new Map<number, Session[]>();
  for (const s of newestFirst(sessions)) {
    const d = new Date(s.outMs);
    d.setHours(0, 0, 0, 0);
    groups.set(d.getTime(), [...(groups.get(d.getTime()) ?? []), s]);
  }
  return [...groups.keys()].sort((a, b) => b - a).map((day) => ({ day, sessions: groups.get(day) ?? [] }));
}

// MARK: Settings

export const shortestChoices = [5, 10, 15, 20, 30, 45, 60];
export const nightChoices = [120, 150, 180, 210, 240, 300, 360];
export const longExitChoices = [30, 60, 90, 120, 180, 240];

/** The choices for a rule, with the hub's current value among them, as `Dropdown` options. */
export function minuteOptions(choices: number[], current: number): { value: number; name: string }[] {
  return [...new Set([...choices, current])].sort((a, b) => a - b).map((value) => ({ value, name: spanText(value) }));
}

/** Why the hub would refuse these rules (its 400), or null. */
export function rulesProblem(s: Pick<SessionSettings, 'shortestMinutes' | 'nightMinutes'>): string | null {
  return s.nightMinutes < s.shortestMinutes ? "A night can't be shorter than the shortest session." : null;
}

export const onChangeNames: Record<OnSettingsChange, string> = { forwardOnly: 'Keep', rebuild: 'Rebuild' };

export const bedModeNames: Record<BedMode, string> = {
  twoSleepers: 'Two sleepers',
  leftOnly: 'Left side only',
  rightOnly: 'Right side only',
  oneSleeper: 'One sleeper',
};

export const bedModeSettings: BedModeSetting[] = ['auto', 'twoSleepers', 'leftOnly', 'rightOnly', 'oneSleeper'];

export const bedModeSettingName = (mode: BedModeSetting) => (mode === 'auto' ? 'From the profiles' : bedModeNames[mode]);

// MARK: Rebuilds

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** What a finished rebuild did: "1 added, 2 changed · 41 the same · 1 left as it was", or why it failed. */
export function rebuildResult(run: RebuildRun): string {
  if (run.error) return `Didn't finish: ${run.error}`;
  const moved = [run.added > 0 ? `${run.added} added` : null, run.changed > 0 ? `${run.changed} changed` : null, run.removed > 0 ? `${run.removed} removed` : null].filter(
    (part): part is string => part !== null,
  );
  const parts = [moved.length > 0 ? moved.join(', ') : 'Nothing changed'];
  if (run.unchanged > 0 && moved.length > 0) parts.push(`${run.unchanged} the same`);
  if (run.protected > 0) parts.push(`${plural(run.protected, 'session', 'sessions')} left as ${run.protected === 1 ? 'it was' : 'they were'}`);
  return parts.join(' · ');
}

/** Why a rebuild ran: "after a rule changed", "by hand", "after a session ended". */
export function rebuildReason(reason: RebuildRun['reason']): string {
  return reason === 'settings' ? 'after a rule changed' : reason === 'manual' ? 'by hand' : reason === 'hindsight' ? 'after a session ended' : reason;
}

/** How many days a rebuild covered, at least one. */
export const rebuildDays = (run: Pick<RebuildRun, 'fromMs' | 'toMs'>) => Math.max(Math.round((run.toMs - run.fromMs) / 86_400_000), 1);
