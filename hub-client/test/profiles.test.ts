import { expect, it } from "vitest";
import { profileSaveCommand } from "../src/index.js";
import { state } from "./fixtures/state.js";

const alex = { ...state.profiles[0]!, isPaused: false, revision: "edited" };
const sam = { ...alex, id: "sam", revision: "confirmed" };

it("submits the edited revision and confirmed owners together without changing either one", () => {
  const replacement = { ...alex, zone: "both" as const };
  const other = { ...sam, id: "lee", revision: "other", zone: "right" as const };
  expect(profileSaveCommand(replacement, [sam, other])).toEqual({
    type: "claimProfile",
    profile: replacement,
    conflicts: [{ id: "sam", revision: "confirmed" }, { id: "lee", revision: "other" }],
  });
  expect(sam.isPaused).toBe(false);
  expect(other.isPaused).toBe(false);
});

it("keeps ordinary saves compatible and refuses a switch on an older hub", () => {
  const legacy = state.profiles[0]!;
  expect(profileSaveCommand(legacy)).toEqual({ type: "saveProfile", profile: legacy });
  expect(profileSaveCommand(alex, [{ ...sam, isPaused: true }])).toEqual({ type: "saveProfile", profile: alex });
  expect(() => profileSaveCommand(alex, [{ ...legacy, isPaused: false }])).toThrow("Update the hub");
});
