import assert from 'node:assert/strict';
import { test } from 'node:test';

import { bedOutputWarning } from './bedOutput.ts';

const silent = { isEnabled: true, vibrates: false, thermalWakeMinutes: 0 };
const tone = { ...silent, soundID: 'rise' };
const state = { speaker: { volume: 30, connected: true }, hub: { mode: 'control' } };

test('disabled alarms, default vibration and warmup need no warning', () => {
  assert.ok(bedOutputWarning(silent, state, {}, false));
  for (const alarm of [{ isEnabled: false }, { vibrates: undefined }, { vibrates: true }, { thermalWakeMinutes: 15 }]) {
    assert.equal(bedOutputWarning({ ...silent, ...alarm }, state, {}, false), null);
  }
});

test('an explicit volume overrides the speaker volume, including zero', () => {
  const muted = { ...state, speaker: { volume: 0, connected: true } };
  assert.equal(bedOutputWarning(tone, state, {}, false), null);
  assert.ok(bedOutputWarning({ ...tone, soundVolume: 0 }, state, {}, false));
  assert.ok(bedOutputWarning(tone, muted, {}, false));
  assert.equal(bedOutputWarning({ ...tone, soundVolume: 30 }, muted, {}, false), null);
  assert.ok(bedOutputWarning(tone, { ...state, speaker: { volume: 30, connected: false } }, {}, false));
});

test('only active profiles in control mode get the conditional phone hint', () => {
  assert.match(bedOutputWarning(silent, state, {}, false), /phone/);
  for (const profile of [{ isPaused: true }, { isAway: true }]) {
    assert.doesNotMatch(bedOutputWarning(silent, state, profile, false), /phone/);
  }
  assert.doesNotMatch(bedOutputWarning(silent, state, {}, true), /phone/);
  assert.doesNotMatch(bedOutputWarning(silent, { ...state, hub: { mode: 'shadow' } }, {}, false), /phone/);
});
