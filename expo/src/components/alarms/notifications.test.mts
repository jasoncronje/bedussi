// Run with node --test src/components/alarms/notifications.test.mts
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { setImmediate } from 'node:timers/promises';
import { test } from 'node:test';

const pending = new Map([['other', {}]]);
const shown = new Map([['other', 'A']]);
let schedules = 0;
let delay: Promise<void> | undefined;

// Load the real planner, model and sync code with an in-memory Android notification tray.
globalThis.androidNotifications = {
  SchedulableTriggerInputTypes: { DATE: 'date', WEEKLY: 'bedWeekly' },
  AndroidNotificationPriority: {}, AndroidImportance: {}, AndroidNotificationVisibility: {},
  setNotificationHandler() {},
  async setNotificationChannelAsync() {},
  async setNotificationCategoryAsync() {},
  async requestPermissionsAsync() {},
  async getAllScheduledNotificationsAsync() {
    return [...pending.keys()].map((identifier) => ({ identifier }));
  },
  async cancelScheduledNotificationAsync(id) { pending.delete(id); },
  async scheduleNotificationAsync({ identifier, trigger }) {
    schedules++;
    await delay;
    pending.set(identifier, trigger);
  },
  async getPresentedNotificationsAsync() {
    return [...shown].map(([identifier, alarmID]) => ({ request: { identifier, content: { data: { alarmID } } } }));
  },
  async dismissNotificationAsync(id) { shown.delete(id); },
};

globalThis.bedAlarms = {
  scheduleWeekly(identifier, content, trigger) {
    return globalThis.androidNotifications.scheduleNotificationAsync({ identifier, content, trigger });
  },
};
const modules = new Map([
  ['expo', 'data:text/javascript,export const requireOptionalNativeModule = () => globalThis.bedAlarms'],
  ['react-native', 'data:text/javascript,export const Platform = {OS:"android"}'],
  ['expo-notifications', 'data:text/javascript,export const {' + Object.keys(globalThis.androidNotifications).join(',') + '} = globalThis.androidNotifications'],
  ['@bedussi/hub-client', new URL('../../../../hub-client/src/alarms.ts', import.meta.url).href],
  ['@/design/format', new URL('../../design/format.ts', import.meta.url).href],
  ['../model', new URL('../model.ts', import.meta.url).href],
]);
const hooks = registerHooks({
  resolve(specifier, context, next) {
    const url = modules.get(specifier);
    return url ? { url, shortCircuit: true } : next(specifier, context);
  },
});
const { plan, update } = await import('./notifications.ts');
hooks.deregister();

const now = new Date(2026, 11, 13, 6);
const fireMs = new Date(2026, 11, 13, 7).getTime();
const nextWeekMs = fireMs + 7 * 86400000;
const alarm = { id: 'A', time: { minutes: 420 }, weekdays: [1, 2], isEnabled: true };
const profile = { id: 'P', name: 'Pat', alarms: [alarm, { ...alarm, id: 'B', weekdays: [] }, { ...alarm, id: 'C', weekdays: [] }] };
const control = { hub: { mode: 'control' }, alarms: [{ id: 'a', snoozedUntilMs: fireMs }] };
const skip = { profileId: 'p', alarmId: 'a', weekday: 1, fireMs, nextWeekMs };
const off = { ...control, skippedAlarms: [
  skip,
  { ...skip, alarmId: 'b', nextWeekMs: null },
  { ...skip, profileId: 'different', alarmId: 'c', nextWeekMs: null },
] };
const shadow = { ...control, hub: { mode: 'shadow' } };
const sunday = 'bedussi.alarm.A.1';

test('bed time determines both one-time and repeating alerts across DST and travel', () => {
  for (const [timeZone, start, minutes, expected, following] of [
    ['America/New_York', '2026-03-08T06:55Z', 150, '2026-03-08T07:30Z', '2026-03-15T06:30Z'],
    ['America/New_York', '2026-11-01T04:55Z', 90, '2026-11-01T05:30Z', '2026-11-08T06:30Z'],
    ['Asia/Tokyo', '2026-12-12T23:55Z', 540, '2026-12-13T00:00Z', '2026-12-20T00:00Z'],
  ] as const) {
    const repeat = { ...alarm, weekdays: [1], time: { minutes } };
    const selected = { ...profile, alarms: [repeat, { ...repeat, id: 'B', weekdays: [] }] };
    const state = { ...control, timeZone, alarms: [] };
    const wanted = plan(state, selected, new Date(start));
    const fireMs = Date.parse(expected);
    const nextWeekMs = Date.parse(following);
    assert.equal(wanted.get('bedussi.alarm.B.once').trigger.date.getTime(), fireMs);
    assert.deepEqual(wanted.get(sunday).trigger, {
      type: 'bedWeekly', channelId: 'alarms', weekday: 1, minutes, zoneId: timeZone, skipThrough: 0,
    });
    assert.equal(wanted.size, 2);
    const skipped = plan({ ...state, skippedAlarms: [{ ...skip, fireMs, nextWeekMs }] }, selected, new Date(start));
    assert.deepEqual(skipped.get(sunday).trigger, { ...wanted.get(sunday).trigger, skipThrough: fireMs });
    assert.deepEqual(plan(state, selected, new Date(following)).get(sunday), wanted.get(sunday));
  }
});

test('sixteen daily alarms retain the same weekly rules beyond the old horizon', () => {
  const date = new Date('2026-12-13T06:00Z');
  const alarms = Array.from({ length: 16 }, (_, i) => ({
    ...alarm, id: String(i), weekdays: [1, 2, 3, 4, 5, 6, 7], time: { minutes: 450 - i },
  }));
  const state = { ...control, timeZone: 'UTC', alarms: [{ id: '0', snoozedUntilMs: date.getTime() + 60000 }] };
  const selected = { ...profile, alarms };
  const wanted = plan(state, selected, date);
  assert.equal(wanted.size, 113);
  assert.equal(wanted.delete('bedussi.alarm.0.snooze'), true);
  assert.deepEqual(plan(state, selected, new Date('2028-12-14T06:00Z')), wanted);
});

test('a new hub zone replaces old dates and preserves absolute snoozes', async () => {
  const date = new Date('2026-12-13T06:00Z');
  const state = { ...control, timeZone: 'America/New_York', alarms: [{ id: 'a', snoozedUntilMs: date.getTime() + 60000 }] };
  const legacy = 'bedussi.alarm.A.' + Date.parse('2026-12-13T12:00Z');
  pending.set(legacy, {});
  update(state, profile, date);
  await setImmediate();
  assert.ok(!pending.has(legacy));
  assert.equal(pending.get(sunday).zoneId, 'America/New_York');
  const before = schedules;
  update(state, profile, date);
  await setImmediate();
  assert.equal(schedules, before);
  update({ ...state, timeZone: 'America/Los_Angeles' }, profile, date);
  await setImmediate();
  assert.equal(pending.get(sunday).zoneId, 'America/Los_Angeles');
  assert.equal(pending.get('bedussi.alarm.A.snooze').date, date.getTime() + 60000);
  update(shadow, profile, date);
  await setImmediate();
  assert.deepEqual([...pending.keys()], ['other']);
  assert.equal(plan({ ...control, timeZone: 'bad/zone' }, profile, now).get(sunday).trigger.zoneId, undefined);
});

test('Off replaces only the skipped weekday and drops only the skipped one-off', () => {
  const legacy = plan(control, profile, now);
  assert.equal(legacy.size, 5);
  assert.equal(legacy.get(sunday).trigger.type, 'bedWeekly');
  const wanted = plan(off, profile, now);
  assert.deepEqual(wanted.get(sunday).trigger, { ...legacy.get(sunday).trigger, skipThrough: fireMs });
  assert.equal(wanted.has('bedussi.alarm.B.once'), false);
  for (const key of ['A.2', 'C.once', 'A.snooze']) {
    assert.deepEqual(wanted.get('bedussi.alarm.' + key), legacy.get('bedussi.alarm.' + key));
  }
});

test('sync restores weekly repeats, deduplicates updates and clears only owned alerts', async () => {
  const ringing = { ...control, alarms: [{ id: 'a', snoozedUntilMs: null }] };
  shown.set(sunday, 'A');
  update(off, profile, now);
  await setImmediate();
  assert.equal(pending.get(sunday).skipThrough, fireMs);
  assert.equal(shown.has(sunday), false);
  shown.set(sunday, 'A');
  const skippedCount = schedules;
  update(ringing, profile, now);
  await setImmediate();
  assert.equal(pending.get(sunday).type, 'bedWeekly');
  assert.equal(schedules - skippedCount, 2); // Only Sunday and the one-off return.
  assert.ok(shown.has(sunday));
  const before = schedules;
  update(ringing, profile, now);
  await setImmediate();
  assert.equal(schedules, before);
  for (const [state, selected] of [[shadow, profile], [ringing, null], [control, { ...profile, alarms: [] }]]) {
    update(ringing, profile, now);
    await setImmediate();
    shown.set(sunday, 'A');
    update(state, selected, now);
    await setImmediate();
    assert.deepEqual([...pending.keys()], ['other']);
    assert.deepEqual([...shown.keys()], ['other']);
  }
});

test('a late native schedule cannot repopulate the queue after shadow mode', async () => {
  const gate = Promise.withResolvers<void>();
  delay = gate.promise;
  const before = schedules;
  update(control, profile, now);
  await setImmediate();
  assert.equal(schedules, before + 1);
  update(shadow, profile, now);
  await setImmediate();
  gate.resolve();
  await setImmediate();
  assert.deepEqual([...pending.keys()], ['other']);
});
