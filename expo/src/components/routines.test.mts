import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { test } from 'node:test';

import { clockText } from '../design/format.ts';
import { me } from '../dev/fixtures.ts';

const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (specifier === '@/design/format') return { url: new URL('../design/format.ts', import.meta.url).href, shortCircuit: true };
    return next(specifier, context);
  },
});
const { activeNightPhase, bedtimeText, nextNight, nightOnEvening, nightStart, powerCommands, startLevel, target } = await import('./model.ts');
const { newRoutine, routineMoves, withRoutine } = await import('./routines.ts');
hooks.deregister();

const friday = new Date(2026, 11, 11, 20);
const saturday = (hour, minute = 0) => new Date(2026, 11, 12, hour, minute);
const late = { id: 'late', name: 'Late', weekdays: [6], bedtime: { minutes: 30 }, bedtimeLevel: -30 };
const profile = { ...me, routines: [late], alarms: [] };

test('no legacy fallback for omitted, empty, disabled or unassigned routines', () => {
  for (const routines of [undefined, [], [{ ...late, isEnabled: false }], [{ ...late, weekdays: [] }]]) {
    const off = { ...profile, routines };
    assert.equal(bedtimeText(off, friday), 'Off');
    assert.equal(nextNight(off, friday), null);
    assert.equal(target(off, saturday(1)), null);
    assert.equal(startLevel(off, friday), me.night.bedtimeLevel);
  }
});

test('Friday after midnight belongs to Friday evening, even when the clock reads Saturday', () => {
  const bedtime = saturday(0, 30);
  assert.equal(bedtimeText(profile, friday), clockText(bedtime));
  assert.equal(bedtimeText(profile, saturday(0)), 'Off');
  assert.deepEqual(nextNight(profile, saturday(0))?.bedtime, bedtime);
  assert.deepEqual(nextNight(profile, bedtime)?.bedtime, new Date(2026, 11, 19, 0, 30));
  for (const minutes of [719, 720]) {
    const p = { ...profile, routines: [{ ...late, bedtime: { minutes } }] };
    assert.deepEqual(nightOnEvening(p, friday)?.bedtime, minutes === 719 ? saturday(11, 59) : new Date(2026, 11, 11, 12));
  }
});

test('the first enabled schedule wins, overrides only bedtime and runs through its lead and fallback', () => {
  const p = { ...profile, routines: [{ ...late, isEnabled: false }, late, { ...late, id: 'other', bedtimeLevel: 10 }] };
  assert.equal(startLevel(p, friday), -30);
  assert.equal(nightStart(p, new Date(2026, 11, 11, 23, 59)), null);
  assert.deepEqual(target(p, saturday(0)), { phase: 'bedtime', level: -30 });
  assert.deepEqual(target(p, saturday(1, 30)), { phase: 'night', level: me.night.nightLevel });
  assert.deepEqual(target(p, saturday(5, 30)), { phase: 'dawn', level: me.night.dawnLevel });
  assert.equal(startLevel(p, saturday(6)), -30);
  assert.equal(target(p, saturday(10, 30)), null);
});

test('an alarm within sixteen hours ends the scheduled night after its grace period', () => {
  const alarm = { ...me.alarms[0], weekdays: [7], time: { minutes: 360 } };
  const p = { ...profile, alarms: [alarm] };
  assert.ok(target(p, saturday(6, 29)));
  assert.equal(target(p, saturday(6, 30)), null);
  assert.ok(target({ ...p, alarms: [{ ...alarm, time: { minutes: 990 } }] }, saturday(7)));
});

test('hub stages win over clock estimates and power-on preserves the hub bedtime level', () => {
  const stage = { stage: 'night', profileId: profile.id.toLowerCase() };
  assert.equal(activeNightPhase(profile, saturday(0), [stage, null]), 'night');
  assert.equal(activeNightPhase(profile, saturday(0), [null, null]), null);
  assert.equal(activeNightPhase(profile, saturday(0), [{ ...stage, stage: 'alarm' }, null]), 'bedtime');
  assert.equal(activeNightPhase(profile, saturday(0)), 'bedtime');
  const power = { type: 'setPower', zone: profile.zone, isOn: true };
  for (const phase of [null, 'bedtime']) assert.deepEqual(powerCommands(profile, phase, true), [power]);
  for (const phase of ['night', 'dawn']) {
    assert.deepEqual(powerCommands(profile, phase, true), [power, { type: 'setLevel', zone: profile.zone, level: profile.night[phase + 'Level'] }]);
    assert.deepEqual(powerCommands(profile, phase, false), [{ ...power, isOn: false }]);
  }
});

test('new schedules default to weeknights, then free evenings', () => {
  const first = newRoutine([], 'first');
  assert.deepEqual(first.weekdays, [1, 2, 3, 4, 5]);
  assert.deepEqual(newRoutine([first, { ...late, isEnabled: false }], 'second').weekdays, [6, 7]);
  assert.deepEqual(newRoutine([first, late], 'second').weekdays, [7]);
});

test('a save transfers nights atomically, preserves revision and options, and leaves the snapshot intact', () => {
  const draft = { ...late, id: 'second', name: '  Travel ', basePresetID: 'sleep', audio: { soundID: 'waves', minutes: 0 }, bedtimeLevel: 0 };
  const original = { ...profile, routines: [late, { ...late, id: 'paused', isEnabled: false }] };
  assert.match(routineMoves(original.routines, draft), /from Late to Travel/);
  const saved = withRoutine(original, draft);
  assert.equal(saved.revision, original.revision);
  assert.deepEqual(saved.routines.map((r) => r.weekdays), [[], [], [6]]);
  assert.deepEqual(saved.routines[2], { ...draft, name: 'Travel' });
  assert.deepEqual(original.routines[0].weekdays, [6]);
  assert.equal(startLevel(saved, friday), 0);
  const disabled = { ...draft, isEnabled: false };
  assert.equal(routineMoves(original.routines, disabled), '');
  assert.deepEqual(withRoutine(original, disabled).routines[0], late);
  assert.equal(withRoutine(saved, disabled).routines.length, 3);
});
