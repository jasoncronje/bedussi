import { expect, it } from "vitest";
import { alarmBelongsTo, type ActiveAlarm } from "../src/index.js";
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
