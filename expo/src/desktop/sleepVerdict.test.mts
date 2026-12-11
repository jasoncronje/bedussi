// Unit tests for the sleep detector's verdict as the Night and Nights pages read it.
// Run: node --test src/desktop/

import assert from "node:assert/strict";
import { test } from "node:test";

import { errorText, hasStages, signedMinutes, sleepFor, stageMarks, stageText, tallyFor } from "./sleepVerdict.ts";

const MIN = 60_000;
const T0 = 1_800_000_000_000;
const clock = (ms: number) => `t+${Math.round((ms - T0) / MIN)}`;

/** Shaped like logger/sleepdetect.py night_score(). */
const sleep = {
  detector: "baseline-1",
  updatedMs: T0 + 600 * MIN,
  clock: { left: { nightMs: T0 + 30 * MIN, dawnMs: T0 + 270 * MIN }, right: { nightMs: null, dawnMs: null } },
  sides: {
    left: {
      inBedMs: T0,
      onsetMs: T0 + 20 * MIN,
      nightAtMs: T0 + 30 * MIN + 30_000,
      dawnAtMs: T0 + 262 * MIN,
      wakeMs: null,
      asleepNow: true,
      stretches: [
        [T0 + 20 * MIN, T0 + 200 * MIN],
        [T0 + 215 * MIN, null],
      ] as [number, number | null][],
      dawnAfterMinutes: 240,
    },
    right: { inBedMs: null, onsetMs: null, nightAtMs: null, dawnAtMs: null, wakeMs: null, asleepNow: false, stretches: [], dawnAfterMinutes: 240 },
  },
  score: [{ side: "left" as const, onsetErrorMin: 4.2, wakeErrorMin: -3, onsetWithinLimit: true, limitMin: 10 }],
  variants: {},
};

test("a night without a verdict draws nothing", () => {
  assert.equal(sleepFor(null, "left"), null);
  assert.equal(sleepFor(undefined, "both"), null);
  assert.equal(sleepFor({}, "left"), null);
  assert.equal(sleepFor({ sides: null, score: null, clock: null }, "right"), null);
  assert.equal(sleepFor(sleep, "right"), null); // nobody on that side
});

test("a side's profile reads its side; an open stretch ends at the last update", () => {
  const v = sleepFor(sleep, "left")!;
  assert.equal(v.side, "left");
  assert.deepEqual(v.stretches, [
    [T0 + 20 * MIN, T0 + 200 * MIN],
    [T0 + 215 * MIN, T0 + 600 * MIN],
  ]);
  assert.equal(v.asleepMs, (180 + 385) * MIN);
  assert.deepEqual(v.bySleep, { nightMs: T0 + 30 * MIN + 30_000, dawnMs: T0 + 262 * MIN });
  assert.deepEqual(v.byClock, { nightMs: T0 + 30 * MIN, dawnMs: T0 + 270 * MIN });
  assert.equal(v.score?.onsetErrorMin, 4.2);
  assert.equal(hasStages(v), true);
});

test("a whole-bed profile reads the side that slept", () => {
  assert.equal(sleepFor(sleep, "both")!.side, "left");
  const mirrored = { ...sleep, sides: { left: sleep.sides.right, right: sleep.sides.left } };
  assert.equal(sleepFor(mirrored, "both")!.side, "right");
});

test("in bed but never asleep: a verdict with no stretches or stages", () => {
  const awake = { updatedMs: T0 + 60 * MIN, sides: { left: { ...sleep.sides.right, inBedMs: T0 } }, score: [] };
  const v = sleepFor(awake, "left")!;
  assert.deepEqual(v.stretches, []);
  assert.equal(v.asleepMs, 0);
  assert.equal(v.score, null);
  assert.equal(hasStages(v), false);
  assert.deepEqual(stageMarks(v, clock), []);
});

test("an open stretch with no update time is left out, not drawn to nowhere", () => {
  const v = sleepFor({ sides: { left: { ...sleep.sides.left, stretches: [[T0, null]] } } }, "left")!;
  assert.deepEqual(v.stretches, []);
});

test("stage times as text", () => {
  assert.equal(stageText({ nightMs: T0 + 30 * MIN, dawnMs: T0 + 270 * MIN }, clock), "t+30 to t+270");
  assert.equal(stageText({ nightMs: T0 + 30 * MIN, dawnMs: null }, clock), "t+30, no Dawn");
  assert.equal(stageText({ nightMs: null, dawnMs: T0 + 270 * MIN }, clock), "Dawn t+270");
  assert.equal(stageText({ nightMs: null, dawnMs: null }, clock), null);
});

test("marks for both schedules, in time order", () => {
  assert.deepEqual(stageMarks(sleepFor(sleep, "left")!, clock), [
    [T0 + 30 * MIN, "Night by clock"],
    [T0 + 30 * MIN + 30_000, "Night by sleep, asleep since t+20"],
    [T0 + 262 * MIN, "Dawn by sleep"],
    [T0 + 270 * MIN, "Dawn by clock"],
  ]);
});

test("onset error in words and as a signed figure", () => {
  assert.equal(errorText(4.2), "4 min after Eight Sleep");
  assert.equal(errorText(-12.6), "13 min before Eight Sleep");
  assert.equal(errorText(0.3), "Same minute as Eight Sleep");
  assert.equal(errorText(null), null);
  assert.equal(signedMinutes(4.2), "+4");
  assert.equal(signedMinutes(-12.6), "−13");
  assert.equal(signedMinutes(-0.2), "0");
  assert.equal(signedMinutes(undefined), "–");
});

/** Shaped like logger/dashboard.py sleep_tally(): newest first. */
const night = (day: string, side: "left" | "right" | null, err: number) => ({ night: day, side, onsetErrorMin: err, wakeErrorMin: null, within: Math.abs(err) <= 10 });
const tally = {
  scored: 4,
  within: 2,
  needed: 12,
  of: 14,
  limitMin: 10,
  nights: [night("2026-12-10", "left", 3), night("2026-12-10", "right", 14), night("2026-12-09", "left", -25), night("2026-12-08", null, 1)],
  variants: {
    "still-15": { scored: 2, within: 2, nights: [night("2026-12-10", "left", 3), night("2026-12-09", "left", -6)] },
    "new-rule": { scored: 1, within: 0, nights: [night("2026-12-10", "right", 30)] },
  },
};

test("no tally, or none for the profile, draws nothing", () => {
  assert.equal(tallyFor(null, "left"), null);
  assert.equal(tallyFor(undefined, "both"), null);
  assert.equal(tallyFor({ ...tally, nights: [] }, "both"), null);
  assert.equal(tallyFor({ ...tally, nights: [night("2026-12-10", "right", 1)] }, "left"), null);
});

test("a side's profile counts its side's nights, oldest first", () => {
  const t = tallyFor(tally, "left")!;
  assert.deepEqual([t.within, t.scored, t.needed, t.of, t.limitMin], [1, 2, 12, 14, 10]);
  assert.deepEqual(
    t.nights.map((n) => n.night),
    ["2026-12-09", "2026-12-10"],
  );
  assert.deepEqual(t.variants, [{ name: "still-15", title: "15 still minutes", scored: 2, within: 2 }]);
});

test("a whole-bed profile counts every scored night", () => {
  const t = tallyFor(tally, "both")!;
  assert.deepEqual([t.within, t.scored], [2, 4]);
  assert.deepEqual(
    t.variants.map((v) => [v.title, v.within, v.scored]),
    [
      ["15 still minutes", 2, 2],
      ["new-rule", 0, 1],
    ],
  );
});
