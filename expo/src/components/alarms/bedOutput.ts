import type { Alarm, HubState, Profile } from '@bedussi/hub-client';

export function bedOutputWarning(alarm: Alarm, state: HubState, profile: Profile, isDemo: boolean): string | null {
  if (!alarm.isEnabled || alarm.vibrates !== false || alarm.thermalWakeMinutes > 0) return null;

  const volume = alarm.soundVolume ?? state.speaker.volume;
  const hasSound = !!alarm.soundID?.trim() && volume > 0;
  if (hasSound && state.speaker.connected !== false) return null;

  const reason = hasSound
    ? 'Speaker unavailable. No vibration or warmup.'
    : 'The bed will not vibrate, play sound or warm up.';
  if (isDemo || state.hub.mode !== 'control' || profile.isPaused || profile.isAway) return reason;
  return reason + ' A phone alert is possible only if enabled for this profile.';
}
