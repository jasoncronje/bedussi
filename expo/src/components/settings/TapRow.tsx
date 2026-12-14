/** One gesture: what it does, and for how long for a snooze (TapRow.swift). A temperature tap moves one point. */

import type { TapAction, TapGesture } from '@bedussi/hub-client';
import { View } from 'react-native';

import { Dropdown } from '../Controls';

type Kind = 'nothing' | 'warmer' | 'cooler' | 'stopAlarm' | 'snooze';

const kinds: { value: Kind; name: string }[] = [
  { value: 'nothing', name: 'Nothing' },
  { value: 'warmer', name: 'Warmer' },
  { value: 'cooler', name: 'Cooler' },
  { value: 'stopAlarm', name: 'Stop alarm' },
  { value: 'snooze', name: 'Snooze alarm' },
];

const usualKinds: Kind[] = ['nothing', 'warmer', 'cooler'];
const ringingKinds: Kind[] = ['nothing', 'snooze', 'stopAlarm'];

/** Which actions a row offers: the usual gestures (a stop or snooze set before stays while set), or stop and snooze while an alarm rings. */
export type TapKinds = 'usual' | 'ringing';

function offered(set: TapKinds, current: Kind) {
  const list = set === 'ringing' ? ringingKinds : usualKinds.includes(current) ? usualKinds : [...usualKinds, current];
  return list.map((value) => kinds.find((k) => k.value === value)!);
}

export const gestureNames: Record<TapGesture, string> = { double: 'Double tap', triple: 'Triple tap', quad: 'Quad tap' };
export const gestures: TapGesture[] = ['double', 'triple', 'quad'];

/** HubCommand.snoozeMinutes. */
const snoozeMinutes = 9;

function kindOf(action: TapAction | null | undefined): Kind {
  if (!action) return 'nothing';
  return action.type === 'snoozeAlarm' ? 'snooze' : action.type;
}

function actionFor(kind: Kind): TapAction | null {
  switch (kind) {
    case 'nothing':
      return null;
    case 'warmer':
      return { type: 'warmer', steps: 1 };
    case 'cooler':
      return { type: 'cooler', steps: 1 };
    case 'stopAlarm':
      return { type: 'stopAlarm' };
    case 'snooze':
      return { type: 'snoozeAlarm', minutes: snoozeMinutes };
  }
}

const sortedWith = (list: number[], value: number) => [...new Set([...list, value])].sort((a, b) => a - b);

export function TapRow({
  gesture,
  action,
  onChange,
  kinds: set,
  showsLine,
}: {
  gesture: TapGesture;
  action: TapAction | null;
  onChange: (action: TapAction | null) => void;
  kinds: TapKinds;
  showsLine: boolean;
}) {
  return (
    <View>
      <Dropdown
        title={gestureNames[gesture]}
        selection={kindOf(action)}
        options={offered(set, kindOf(action))}
        showsLine={showsLine}
        onSelect={(kind) => {
          if (kind === kindOf(action)) return;
          onChange(actionFor(kind));
        }}
      />
      {action && action.type === 'snoozeAlarm' ? (
        <View style={{ paddingLeft: 16 }}>
          <Dropdown
            title="For"
            selection={action.minutes}
            options={sortedWith([5, 9, 10, 15, 20], action.minutes).map((minutes) => ({ value: minutes, name: `${minutes} min` }))}
            onSelect={(minutes) => onChange({ type: 'snoozeAlarm', minutes })}
          />
        </View>
      ) : null}
    </View>
  );
}
