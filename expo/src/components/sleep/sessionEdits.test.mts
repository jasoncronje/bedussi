// Unit tests for the session settings, hand edits and rebuild wording.
// Run: node --test src/components/sleep/

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  byWakeDay,
  exitsText,
  hasSessionEdits,
  minuteOptions,
  minutesOfDay,
  msText,
  nearestAt,
  nightChoices,
  rebuildDays,
  rebuildReason,
  rebuildResult,
  rulesProblem,
  spanText,
  timesProblem,
} from "./sessionEdits.ts";

const at = (day: number, hour: number, minute = 0) => new Date(2026, 11, day, hour, minute).getTime();

const run = {
  reason: "settings",
  atMs: at(11, 14),
  fromMs: at(11, 14) - 30 * 86_400_000,
  toMs: at(11, 14),
  added: 1,
  changed: 2,
  removed: 0,
  unchanged: 41,
  protected: 1,
  error: null as string | null,
};

const session = (id: number, outMs: number) =>
  ({ id, outMs, inMs: outMs - 3_600_000 }) as Parameters<typeof byWakeDay>[0][number];

test("the screens show only on a hub that has the routes", () => {
  assert.equal(hasSessionEdits({ presence: { bedModeSetting: "auto" } } as never), true);
  assert.equal(hasSessionEdits({ presence: { bedMode: "twoSleepers" } } as never), false);
  assert.equal(hasSessionEdits(null), false);
});

test("durations read as hours and minutes", () => {
  assert.equal(spanText(15), "15 min");
  assert.equal(spanText(180), "3 h");
  assert.equal(spanText(150), "2 h 30 min");
  assert.equal(msText(27_360_000), "7 h 36 min");
  assert.equal(msText(29_000), "0 min");
});

test("a time of day lands on the moment nearest the old one", () => {
  // 23:40 moved to 00:10 is the next morning, not the morning before.
  assert.equal(nearestAt(at(8, 23, 40), 10), at(9, 0, 10));
  // 00:20 moved to 23:50 is the evening before.
  assert.equal(nearestAt(at(9, 0, 20), 23 * 60 + 50), at(8, 23, 50));
  // An ordinary move stays on its day, and seconds are dropped.
  assert.equal(nearestAt(at(9, 6, 52) + 31_000, 7 * 60 + 15), at(9, 7, 15));
  assert.equal(nearestAt(at(9, 6, 52), 6 * 60 + 52), at(9, 6, 52));
  assert.equal(minutesOfDay(at(9, 6, 52)), 412);
});

test("times the hub would refuse are caught first", () => {
  assert.equal(timesProblem(at(8, 23), at(9, 7)), null);
  assert.match(timesProblem(at(9, 7), at(9, 7)) ?? "", /after/);
  assert.match(timesProblem(at(9, 7), at(8, 23)) ?? "", /after/);
  assert.equal(timesProblem(at(8, 0), at(9, 12)), null);
  assert.match(timesProblem(at(8, 0), at(9, 12, 1)) ?? "", /36 hours/);
});

test("exits read with their time out", () => {
  assert.equal(exitsText({ exits: 0, exitMs: 0 }), null);
  assert.equal(exitsText({ exits: 1, exitMs: 480_000 }), "1 exit · 8 min out");
  assert.equal(exitsText({ exits: 3, exitMs: 0 }), "3 exits");
});

test("sessions group by the day they ended, newest first", () => {
  const groups = byWakeDay([session(1, at(8, 7)), session(2, at(9, 15)), session(3, at(9, 7)), session(4, at(8, 23, 59))]);
  assert.deepEqual(
    groups.map((g) => g.sessions.map((s) => s.id)),
    [
      [2, 3],
      [4, 1],
    ],
  );
  assert.equal(groups[0]!.day, at(9, 0));
});

test("a rule's choices include the hub's own value", () => {
  assert.deepEqual(
    minuteOptions(nightChoices, 180).map((o) => o.name),
    ["2 h", "2 h 30 min", "3 h", "3 h 30 min", "4 h", "5 h", "6 h"],
  );
  assert.deepEqual(
    minuteOptions([15, 30], 25).map((o) => o.value),
    [15, 25, 30],
  );
  assert.equal(rulesProblem({ shortestMinutes: 15, nightMinutes: 180 }), null);
  assert.equal(rulesProblem({ shortestMinutes: 15, nightMinutes: 15 }), null);
  assert.match(rulesProblem({ shortestMinutes: 60, nightMinutes: 45 }) ?? "", /shorter/);
});

test("a rebuild's result reads as what changed", () => {
  assert.equal(rebuildResult(run), "1 added, 2 changed · 41 the same · 1 session left as it was");
  assert.equal(rebuildResult({ ...run, added: 0, changed: 0, protected: 0 }), "Nothing changed");
  assert.equal(rebuildResult({ ...run, added: 0, changed: 0, removed: 3, unchanged: 0, protected: 2 }), "3 removed · 2 sessions left as they were");
  assert.equal(rebuildResult({ ...run, error: "left side has no baseline yet" }), "Didn't finish: left side has no baseline yet");
  assert.equal(rebuildReason("settings"), "after a rule changed");
  assert.equal(rebuildReason("manual"), "by hand");
  assert.equal(rebuildReason("hindsight"), "after a session ended");
  assert.equal(rebuildDays(run), 30);
  assert.equal(rebuildDays({ fromMs: 0, toMs: 3_600_000 }), 1);
});
