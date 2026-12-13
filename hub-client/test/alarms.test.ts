import { expect, it } from "vitest";
import { alarmBelongsTo, ringingAlarm, type ActiveAlarm } from "../src/index.js";
import { state } from "./fixtures/state.js";

it("matches nap wakes and snoozes by profile even without saved alarms", () => {
  const owner = { ...state.profiles[0]!, alarms: [] };
  const partner = { ...owner, id: "another-profile" };
  const nap: ActiveAlarm = {
    id: "new-nap",
    isNap: true,
    profileId: owner.id.toLowerCase(),
    sides: ["left"],
    startedAtMs: 1000,
    ringingUntilMs: 1801000,
    snoozedUntilMs: null,
  };
  expect(alarmBelongsTo(nap, owner)).toBe(true);
  expect(alarmBelongsTo(nap, partner)).toBe(false);
  const snoozed = { ...nap, ringingUntilMs: null, snoozedUntilMs: 541000 };
  expect(alarmBelongsTo(snoozed, owner)).toBe(true);
  expect(alarmBelongsTo(snoozed, partner)).toBe(false);
});

it("matches alarms from older hubs by saved alarm ID", () => {
  expect(alarmBelongsTo(state.alarms[0]!, state.profiles[0]!)).toBe(true);
  expect(alarmBelongsTo(state.alarms[0]!, { ...state.profiles[0]!, alarms: [] })).toBe(false);
});

it("keeps Stop for an orphan without selecting a partner, preview or snooze", () => {
  const own = state.alarms[0]!;
  const orphan = { ...own, id: "removed" };
  const both = { ...state, alarms: [orphan, own] };
  expect(ringingAlarm(both, state.profiles[0]!)).toBe(own);
  expect(ringingAlarm(both, null)).toBe(orphan);
  expect(ringingAlarm(state, null)).toBeNull();
  expect(ringingAlarm({ ...state, profiles: [] }, null)).toBe(own);
  expect(ringingAlarm({ ...both, hub: { ...state.hub, mode: "shadow" } }, null)).toBeNull();
  const hidden = [{ ...orphan, snoozedUntilMs: 123 }, { ...orphan, id: " " }, { ...orphan, id: "preview" }];
  expect(ringingAlarm({ ...state, alarms: hidden }, null)).toBeNull();
});
