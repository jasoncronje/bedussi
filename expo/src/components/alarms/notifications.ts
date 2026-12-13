/**
 * How the phone learns an alarm rings while the app is in the background,
 * ported from the iOS app's AlarmNotifications.swift.
 *
 * The hub has no way to wake a phone (no push), so the phone schedules its
 * own local notifications from the alarms it knows: one per weekday of each
 * enabled alarm of the profile whose alarms ring on this phone, one for a
 * one-time alarm, and one for a snooze's ring-again time. They fire at the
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

import { isRunning, nextFireDate } from '../model';

export const isSupported = Platform.OS === 'android';

/** HubCommand.snoozeMinutes. */
export const snoozeMinutes = 9;

const channel = 'alarms';
const category = 'alarm';
const prefix = 'bedussi.alarm.';

export type Action = 'stop' | 'snooze';

interface Planned {
  content: Notifications.NotificationContentInput;
  trigger: Notifications.NotificationTriggerInput;
  signature: string;
}

/** The notifications `profile` needs now, by identifier. Pure. */
export function plan(state: HubState, profile: Profile, now: Date): Map<string, Planned> {
  const out = new Map<string, Planned>();
  const add = (key: string, alarm: Alarm | ActiveAlarm, trigger: Notifications.NotificationTriggerInput, signature: string) => {
    const body = `${profile.name}'s alarm is ringing on the bed.`;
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

  if (isRunning(profile)) {
    for (const alarm of profile.alarms) {
      if (!alarm.isEnabled) continue;
      const hour = Math.floor(alarm.time.minutes / 60);
      const minute = alarm.time.minutes % 60;
      if (alarm.weekdays.length === 0) {
        const date = nextFireDate(alarm, now);
        if (!date) continue;
        add(`${alarm.id}.once`, alarm, { type: Notifications.SchedulableTriggerInputTypes.DATE, date, channelId: channel, delivery: 'alarmClock' }, String(date.getTime()));
      } else {
        for (const weekday of alarm.weekdays) {
          add(
            `${alarm.id}.${weekday}`,
            alarm,
            { type: Notifications.SchedulableTriggerInputTypes.WEEKLY, weekday, hour, minute, channelId: channel, delivery: 'alarmClock' },
            `${hour}:${minute}`,
          );
        }
      }
    }
  }
  for (const active of state.alarms) {
    const until = active.snoozedUntilMs;
    if (until === null || until <= now.getTime() || !alarmBelongsTo(active, profile)) continue;
    const alarm = active.isNap ? active : profile.alarms.find((a) => a.id.toLowerCase() === active.id.toLowerCase());
    if (!alarm) continue;
    add(`${alarm.id}.snooze`, alarm, { type: Notifications.SchedulableTriggerInputTypes.DATE, date: until, channelId: channel, delivery: 'alarmClock' }, String(until));
  }
  return out;
}

let installed = false;
let askedPermission = false;
/** Identifier to signature of what is scheduled now. */
let scheduled = '';
/** What update() last saw, for reschedule(). */
let last: { state: HubState; profile: Profile | null } | null = null;
/** Null until the first state, so the first one always clears what rang while the app was not looking. */
let ringing: string | null = null;

/** Once at launch: the channel, the Stop and Snooze buttons, and no banner while the app is open (the ringing screen shows instead). */
export async function install(): Promise<void> {
  if (!isSupported || installed) return;
  installed = true;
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
  const wanted = profile ? plan(state, profile, now) : new Map<string, Planned>();
  const signature = JSON.stringify([...wanted].map(([id, p]) => [id, p.signature]).sort());
  if (signature !== scheduled) {
    scheduled = signature;
    void (async () => {
      await install();
      const old = await Notifications.getAllScheduledNotificationsAsync();
      await Promise.all(old.filter((n) => n.identifier.startsWith(prefix)).map((n) => Notifications.cancelScheduledNotificationAsync(n.identifier)));
      for (const [identifier, p] of wanted) {
        await Notifications.scheduleNotificationAsync({ identifier, content: p.content, trigger: p.trigger }).catch(() => {});
      }
    })();
    if (wanted.size > 0) askPermission();
  }

  const nowRinging = ringingIDs(state.alarms);
  const key = [...nowRinging].sort().join(',');
  if (key !== ringing) {
    ringing = key;
    clearDelivered(nowRinging);
  }
}

const ringingIDs = (alarms: ActiveAlarm[]) => new Set(alarms.filter((a) => a.snoozedUntilMs === null).map((a) => a.id));

/**
 * Removes shown notifications, and the badge, for alarms that no longer
 * ring. Also called when the app comes to the front, since an alarm stopped
 * while the app slept may leave the state unchanged.
 */
export function clearDelivered(nowRinging: Set<string> = new Set(ringing ? ringing.split(',').filter(Boolean) : [])): void {
  if (!isSupported) return;
  void (async () => {
    const shown = await Notifications.getPresentedNotificationsAsync();
    const stale = shown.filter((n) => {
      const id = n.request.content.data?.alarmID;
      return n.request.identifier.startsWith(prefix) && !(typeof id === 'string' && nowRinging.has(id));
    });
    await Promise.all(stale.map((n) => Notifications.dismissNotificationAsync(n.request.identifier)));
    if (nowRinging.size === 0) await Notifications.setBadgeCountAsync(0).catch(() => false);
  })().catch(() => {});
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
  scheduled = '';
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
