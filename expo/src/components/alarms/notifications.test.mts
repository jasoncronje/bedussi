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
  SchedulableTriggerInputTypes: { DATE: 'date', WEEKLY: 'weekly' },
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

const modules = new Map([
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

test('Off replaces only the skipped weekday and drops only the skipped one-off', () => {
  const legacy = plan(control, profile, now);
  assert.equal(legacy.size, 5);
  assert.equal(legacy.get(sunday).trigger.type, 'weekly');
  const wanted = plan(off, profile, now);
  assert.deepEqual(wanted.get(sunday).trigger, { type: 'date', date: nextWeekMs, channelId: 'alarms', delivery: 'alarmClock' });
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
  assert.equal(pending.get(sunday).date, nextWeekMs);
  assert.equal(shown.has(sunday), false);
  shown.set(sunday, 'A');
  const skippedCount = schedules;
  update(ringing, profile, now);
  await setImmediate();
  assert.equal(pending.get(sunday).type, 'weekly');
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
