/**
 * How the phone learns an alarm rings while the app is in the background,
 * ported from the iOS app's AlarmNotifications.swift.
 *
 * The hub has no way to wake a phone (no push), so the phone schedules its
 * own local notifications from the alarms it knows. They fire at the
 * same minute the hub rings the bed, so they also stand in when the hub is
 * down. Stop and Snooze on a notification open the app, which sends them to
 * the hub. A notification whose alarm no longer rings is cleared when the app
 * next sees the hub's state, or comes to the front.
 *
 * Android only: the web has no scheduled notifications.
 */

import { alarmBelongsTo, type ActiveAlarm, type Alarm, type HubState, type Profile } from '@bedussi/hub-client';
import * as Notifications from 'expo-notifications';
import { Platform } from 'react-native';

import { timeText } from '@/design/format';

import { bedAlarmDate, bedDay, isRunning, nextFireDate } from '../model';

export const isSupported = Platform.OS === 'android';

/** HubCommand.snoozeMinutes. */
export const snoozeMinutes = 9;

const channel = 'alarms';
const category = 'alarm';
const prefix = 'bedussi.alarm.';
// Android's weekly trigger follows the phone on trips. Queue absolute dates
// instead, leaving space under AlarmManager's limit for snoozes and one-offs.
const daysAhead = 56;
const maxRepeats = 336;

export type Action = 'stop' | 'snooze';

interface Planned {
  content: Notifications.NotificationContentInput;
  trigger: Notifications.NotificationTriggerInput;
  signature: string;
}

/** The notifications `profile` needs now, by identifier. Pure. */
export function plan(state: HubState, profile: Profile | null, now: Date): Map<string, Planned> {
  const out = new Map<string, Planned>();
  if (!profile || state.hub.mode !== 'control') return out;
  const skips = state.skippedAlarms?.filter((row) => row.profileId.toLowerCase() === profile.id.toLowerCase());
  const add = (key: string, alarm: Alarm | ActiveAlarm, trigger: Notifications.NotificationTriggerInput, signature: string) => {
    const body = `${profile.name}'s alarm.`;
    out.set(prefix + key, {
      content: {
        title: 'time' in alarm ? `Alarm · ${timeText(alarm.time.minutes)}` : 'Nap over',
        body,
        sound: 'default',
        categoryIdentifier: category,
        priority: Notifications.AndroidNotificationPriority.MAX,
        data: { alarmID: alarm.id },
      },
      trigger,
      signature: signature + body,
    });
  };

  // Put imminent snoozes ahead of the rolling queue on a cold launch.
  for (const active of state.alarms) {
    const until = active.snoozedUntilMs;
    if (until === null || until <= now.getTime() || !alarmBelongsTo(active, profile)) continue;
    const alarm = active.isNap ? active : profile.alarms.find((a) => a.id.toLowerCase() === active.id.toLowerCase());
    if (!alarm) continue;
    add(`${alarm.id}.snooze`, alarm, { type: Notifications.SchedulableTriggerInputTypes.DATE, date: until, channelId: channel, delivery: 'alarmClock' }, String(until));
  }

  if (isRunning(profile)) {
    const today = bedDay(now, state.timeZone);
    const repeats: Alarm[] = [];
    for (const alarm of profile.alarms) {
      if (!alarm.isEnabled) continue;
      const skipped = skips?.filter((row) => row.alarmId.toLowerCase() === alarm.id.toLowerCase());
      const hour = Math.floor(alarm.time.minutes / 60);
      const minute = alarm.time.minutes % 60;
      if (alarm.weekdays.length === 0) {
        if (skipped?.some((row) => row.nextWeekMs === null)) continue;
        const date = nextFireDate(alarm, now, state.timeZone);
        if (!date) continue;
        add(`${alarm.id}.once`, alarm, { type: Notifications.SchedulableTriggerInputTypes.DATE, date, channelId: channel, delivery: 'alarmClock' }, String(date.getTime()));
      } else if (today) {
        repeats.push(alarm);
      } else {
        for (const weekday of alarm.weekdays) {
          const nextWeek = skipped?.find((row) => row.weekday === weekday)?.nextWeekMs;
          if (nextWeek != null && nextWeek > now.getTime()) {
            // A weekly trigger cannot skip one occurrence. Restore it when the hub drops this row.
            add(
              `${alarm.id}.${weekday}`,
              alarm,
              { type: Notifications.SchedulableTriggerInputTypes.DATE, date: nextWeek, channelId: channel, delivery: 'alarmClock' },
              String(nextWeek),
            );
            continue;
          }
          add(
            `${alarm.id}.${weekday}`,
            alarm,
            { type: Notifications.SchedulableTriggerInputTypes.WEEKLY, weekday, hour, minute, channelId: channel, delivery: 'alarmClock' },
            `${hour}:${minute}`,
          );
        }
      }
    }
    if (today && state.timeZone && repeats.length) {
      repeats.sort((a, b) => a.time.minutes - b.time.minutes);
      let count = 0;
      for (let offset = 0; offset < daysAhead && count < maxRepeats; offset++) {
        const day = today.add({ days: offset });
        for (const alarm of repeats) {
          const date = bedAlarmDate(alarm, day, state.timeZone);
          if (!date || date <= now) continue;
          const fire = date.getTime();
          if (skips?.some((row) => row.alarmId.toLowerCase() === alarm.id.toLowerCase() && row.fireMs === fire)) continue;
          add(`${alarm.id}.${fire}`, alarm, {
            type: Notifications.SchedulableTriggerInputTypes.DATE, date: fire, channelId: channel, delivery: 'alarmClock',
          }, String(fire));
          if (++count === maxRepeats) break;
        }
      }
    }
  }
  return out;
}

let installation: Promise<void> | undefined;
let askedPermission = false;
/** The latest request can supersede a native call in flight. Only reuse confirmed writes. */
let requested: Map<string, Planned> | null = null;
const applied = new Map<string, string>();
let pendingWrites = Promise.resolve();
let deliveredWrites = Promise.resolve();
/** What update() last saw, for reschedule(). */
let last: { state: HubState; profile: Profile | null } | null = null;
let lastPlanKey: string | undefined;
/** Undefined before sync, null when this phone must stay silent. */
let ringing: string | null | undefined;

/** Once at launch: the channel, the Stop and Snooze buttons, and no banner while the app is open (the ringing screen shows instead). */
export async function install(): Promise<void> {
  if (!isSupported) return;
  installation ??= installChannel().catch((error) => {
    installation = undefined;
    throw error;
  });
  return installation;
}

async function installChannel() {
  Notifications.setNotificationHandler({
    handleNotification: async () => ({ shouldShowBanner: false, shouldShowList: false, shouldPlaySound: false, shouldSetBadge: false }),
  });
  await Notifications.setNotificationChannelAsync(channel, {
    name: 'Alarms',
    description: 'When an alarm rings on the bed',
    // eslint-disable-next-line import/namespace -- re-exported through export *, which the lint rule can't follow; tsc checks it
    importance: Notifications.AndroidImportance.MAX,
    // No `sound`: a channel without one plays the phone's default
    // notification sound. Here a name means a bundled file.
    vibrationPattern: [0, 400, 200, 400],
    // eslint-disable-next-line import/namespace -- as above
    lockscreenVisibility: Notifications.AndroidNotificationVisibility.PUBLIC,
    bypassDnd: false,
  });
  await Notifications.setNotificationCategoryAsync(category, [
    { identifier: 'snooze', buttonTitle: `Snooze ${snoozeMinutes} min`, options: { opensAppToForeground: true } },
    { identifier: 'stop', buttonTitle: 'Stop', options: { opensAppToForeground: true } },
  ]);
}

/**
 * Brings the notifications in line with the hub's alarms. Cheap to call on
 * every state: it only touches the system when something changed. `profile`
 * null (no profile rings here, or the demo bed) removes them all.
 */
export function update(state: HubState, profile: Profile | null, now: Date = new Date()): void {
  if (!isSupported) return;
  last = { state, profile };
  // Sensor updates are frequent. Recompute the calendar only for a changed
  // schedule, a new minute, or a failed native write.
  const planKey = JSON.stringify([Math.floor(now.getTime() / 60000), state.hub.mode, state.timeZone,
    profile?.id, profile?.name, profile?.isPaused, profile?.isAway, profile?.alarms, state.alarms, state.skippedAlarms]);
  if (requested && planKey === lastPlanKey && ringing !== undefined) return;
  lastPlanKey = planKey;
  const wanted = plan(state, profile, now);
  const changed = wanted.size !== requested?.size || [...wanted].some(([id, p]) => requested?.get(id)?.signature !== p.signature);
  if (changed) {
    requested = wanted;
    pendingWrites = pendingWrites.then(() => reconcile(wanted)).catch(() => {
      // Retry on the next state, even if its plan is identical.
      if (requested === wanted) requested = null;
    });
  }

  const key = profile && state.hub.mode === 'control'
    ? state.alarms
        .filter((a) => a.snoozedUntilMs === null && alarmBelongsTo(a, profile))
        .map((a) => a.id.toLowerCase())
        .sort()
        .join(',')
    : null;
  if (changed || key !== ringing) {
    ringing = key;
    clearDelivered();
  }
}

async function reconcile(wanted: Map<string, Planned>) {
  if (requested !== wanted) return;
  const old = await Notifications.getAllScheduledNotificationsAsync();
  for (const id of applied.keys()) {
    if (!wanted.has(id)) applied.delete(id);
  }
  const remaining = new Map(wanted);
  for (const { identifier } of old) {
    if (requested !== wanted) return;
    if (!identifier.startsWith(prefix)) continue;
    const entry = wanted.get(identifier);
    if (entry && applied.get(identifier) === entry.signature) {
      remaining.delete(identifier);
      continue;
    }
    applied.delete(identifier);
    await Notifications.cancelScheduledNotificationAsync(identifier);
  }
  if (!remaining.size || requested !== wanted) return;
  await install();
  if (requested !== wanted) return;
  askPermission();
  let failed = false;
  for (const [identifier, p] of remaining) {
    if (requested !== wanted) return;
    applied.delete(identifier);
    try {
      await Notifications.scheduleNotificationAsync({ identifier, content: p.content, trigger: p.trigger });
      if (requested === wanted) applied.set(identifier, p.signature);
    } catch {
      failed = true;
    }
  }
  if (failed && requested === wanted) requested = null;
}

/** Refill the rolling window even if the hub state stayed the same while the app slept. */
export function onForeground(): void {
  if (last) update(last.state, last.profile);
  clearDelivered();
}

export function clearDelivered(): void {
  if (!isSupported) return;
  deliveredWrites = deliveredWrites.then(async () => {
    const shown = await Notifications.getPresentedNotificationsAsync();
    const nowRinging = new Set(ringing?.split(',').filter(Boolean));
    const stale = shown.filter((n) => {
      const id = n.request.content.data?.alarmID;
      return n.request.identifier.startsWith(prefix) && !(typeof id === 'string' && nowRinging.has(id.toLowerCase()));
    });
    await Promise.all(stale.map((n) => Notifications.dismissNotificationAsync(n.request.identifier)));
    if (!nowRinging.size && stale.length === shown.length) await Notifications.setBadgeCountAsync(0);
  }).catch(() => {
    ringing = undefined;
  });
}

function askPermission() {
  if (askedPermission) return;
  askedPermission = true;
  void Notifications.requestPermissionsAsync().catch(() => {});
}

/** Stop or Snooze tapped on one of these notifications, or null. */
export function actionOf(response: Notifications.NotificationResponse | null | undefined): { action: Action; alarmID: string } | null {
  if (!response) return null;
  const action = response.actionIdentifier;
  const alarmID = response.notification.request.content.data?.alarmID;
  if ((action !== 'stop' && action !== 'snooze') || typeof alarmID !== 'string') return null;
  return { action, alarmID };
}

/**
 * Schedules everything again, e.g. after exact alarms were allowed: Android
 * keeps the inexact timing of notifications scheduled before that.
 */
export function reschedule(): void {
  if (!isSupported || !last) return;
  requested = null;
  applied.clear();
  update(last.state, last.profile);
}

/**
 * Whether Android lets alarms come at the exact minute. Without it (the
 * default for new installs on Android 14 and later) it may hold a scheduled
 * notification back by up to an hour. True where it doesn't apply.
 */
export async function canRingOnTime(): Promise<boolean> {
  if (!isSupported) return true;
  try {
    return (await Notifications.getExactAlarmPermissionsAsync()).granted;
  } catch {
    return true;
  }
}

/** Opens Android's "Alarms & reminders" setting for Bedussi; reschedules on return. True when allowed. */
export async function allowRingOnTime(): Promise<boolean> {
  try {
    const granted = (await Notifications.requestExactAlarmPermissionsAsync()).granted;
    if (granted) reschedule();
    return granted;
  } catch {
    return false;
  }
}
