/** Keeps the phone's alarm notifications in step with the hub, and sends their Stop and Snooze (MainView.swift). */

import * as Notifications from 'expo-notifications';
import { useEffect } from 'react';
import { AppState } from 'react-native';

import { isMockHub } from '@/dev/MockHub';

import { useSettings } from '../settings';
import { useBed } from '../useBed';
import { actionOf, clearDelivered, isSupported, snoozeMinutes, update } from './notifications';

export function AlarmNotifier() {
  return isSupported ? <Notifier /> : null;
}

function Notifier() {
  const { state, profile, send } = useBed();
  const { ringProfileID } = useSettings();
  const ringProfile = state?.profiles.find((p) => p.id.toLowerCase() === ringProfileID?.toLowerCase()) ?? profile;
  // The demo bed rings nothing on the phone.
  const ringsHere = __DEV__ && isMockHub ? null : ringProfile;

  useEffect(() => {
    if (state) update(state, ringsHere);
  }, [state, ringsHere]);

  useEffect(() => {
    const sub = AppState.addEventListener('change', (s) => {
      if (s === 'active') clearDelivered();
    });
    return () => sub.remove();
  }, []);

  // Stop or Snooze tapped on a notification: it opened the app; send it now.
  const response = Notifications.useLastNotificationResponse();
  useEffect(() => {
    const tapped = actionOf(response);
    if (!tapped || !state) return;
    void Notifications.clearLastNotificationResponseAsync();
    if (state.hub.mode !== 'control' || (__DEV__ && isMockHub)) return;
    if (tapped.action === 'stop') send({ type: 'stopAlarm', alarmId: tapped.alarmID });
    else send({ type: 'snoozeAlarm', alarmId: tapped.alarmID, minutes: snoozeMinutes });
    // Once per response, as soon as the hub is connected.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [response, state !== null]);

  return null;
}
