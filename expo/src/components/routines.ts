import type { BedtimeRoutine, Profile } from '@bedussi/hub-client';

import { daysText, orderedWeekdays } from '@/design/format';

export function newRoutine(routines: BedtimeRoutine[], id: string): BedtimeRoutine {
  const taken = new Set(routines.filter((r) => r.isEnabled !== false).flatMap((r) => r.weekdays));
  return {
    id,
    name: routines.length ? '' : 'Weeknights',
    weekdays: routines.length ? orderedWeekdays.filter((day) => !taken.has(day)) : [1, 2, 3, 4, 5],
    isEnabled: true,
    bedtime: { minutes: 22 * 60 },
  };
}

export function routineDays(routine: BedtimeRoutine): string {
  return routine.weekdays.length ? daysText(routine) : 'No days';
}

export function routineTitle(routine: BedtimeRoutine): string {
  return routine.name?.trim() || routineDays(routine);
}

export function routineMoves(routines: BedtimeRoutine[], draft: BedtimeRoutine): string {
  if (draft.isEnabled === false) return '';
  const moves: string[] = [];
  for (const other of routines) {
    if (other.id === draft.id || other.isEnabled === false) continue;
    const weekdays = other.weekdays.filter((day) => draft.weekdays.includes(day));
    if (weekdays.length) {
      moves.push(`Saving moves ${daysText({ weekdays })} from ${routineTitle(other)} to ${routineTitle(draft)}.`);
    }
  }
  return moves.join('\n');
}

// Keep the original profile revision and move all selected evenings in the same save.
export function withRoutine(profile: Profile, draft: BedtimeRoutine): Profile {
  const saved = { ...draft, name: draft.name?.trim() };
  const original = profile.routines ?? [];
  const routines = original.map((other) => {
    if (other.id === saved.id) return saved;
    if (saved.isEnabled === false) return other;
    return { ...other, weekdays: other.weekdays.filter((day) => !saved.weekdays.includes(day)) };
  });
  if (!original.some((r) => r.id === saved.id)) routines.push(saved);
  return { ...profile, routines };
}
