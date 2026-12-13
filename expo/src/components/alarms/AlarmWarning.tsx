import type { Alarm, HubState, Profile } from '@bedussi/hub-client';

import { isMockHub } from '@/dev/MockHub';

import { T } from '../Text';
import { bedOutputWarning } from './bedOutput';

export function AlarmWarning({ alarm, state, profile }: { alarm: Alarm; state: HubState; profile: Profile }) {
  const warning = bedOutputWarning(alarm, state, profile, __DEV__ && isMockHub);
  return warning ? <T variant="subheadline" tone="warm">{warning}</T> : null;
}
