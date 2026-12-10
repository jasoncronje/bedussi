/** One gesture: what it does, and how much for those that take an amount (TapRow.swift). */

import type { TapAction, TapGesture } from '@bedussi/hub-client';
import { View } from 'react-native';

import { unitValue, type TemperatureUnit } from '@/design/format';

import { Dropdown } from '../Controls';

type Kind = 'nothing' | 'warmer' | 'cooler' | 'stopAlarm' | 'snooze';

const kinds: { value: Kind; name: string }[] = [
  { value: 'nothing', name: 'Nothing' },
  { value: 'warmer', name: 'Warmer' },
  { value: 'cooler', name: 'Cooler' },
  { value: 'stopAlarm', name: 'Stop alarm' },
  { value: 'snooze', name: 'Snooze alarm' },
];

export const gestureNames: Record<TapGesture, string> = { double: 'Double tap', triple: 'Triple tap', quad: 'Quad tap' };
export const gestures: TapGesture[] = ['double', 'triple', 'quad'];

/** A step is ten levels: one point, or about that in degrees. */
const levelsPerStep = 10;
/** HubCommand.snoozeMinutes. */
const snoozeMinutes = 9;

function kindOf(action: TapAction | null | undefined): Kind {
  if (!action) return 'nothing';
  return action.type === 'snoozeAlarm' ? 'snooze' : action.type;
}

function actionFor(kind: Kind, steps: number): TapAction | null {
  switch (kind) {
    case 'nothing':
      return null;
    case 'warmer':
      return { type: 'warmer', steps };
    case 'cooler':
      return { type: 'cooler', steps };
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
  unit,
  showsLine,
}: {
  gesture: TapGesture;
  action: TapAction | null;
  onChange: (action: TapAction | null) => void;
  unit: TemperatureUnit;
  showsLine: boolean;
}) {
  const amount = (steps: number) => {
    if (unit === 'scale') return steps === 1 ? '1 point' : `${steps} points`;
    const degrees = unitValue(unit, steps * levelsPerStep) - unitValue(unit, 0);
    return `${degrees.toFixed(unit === 'celsius' ? 1 : 0)} ${unit === 'celsius' ? '°C' : '°F'}`;
  };

  return (
    <View>
      <Dropdown
        title={gestureNames[gesture]}
        selection={kindOf(action)}
        options={kinds}
        showsLine={showsLine}
        onSelect={(kind) => {
          if (kind === kindOf(action)) return;
          const steps = action && (action.type === 'warmer' || action.type === 'cooler') ? action.steps : 1;
          onChange(actionFor(kind, steps));
        }}
      />
      {action && (action.type === 'warmer' || action.type === 'cooler') ? (
        <View style={{ paddingLeft: 16 }}>
          <Dropdown
            title="By"
            selection={action.steps}
            options={sortedWith([1, 2, 3, 4, 5], action.steps).map((steps) => ({ value: steps, name: amount(steps) }))}
            onSelect={(steps) => onChange(actionFor(kindOf(action), steps))}
          />
        </View>
      ) : null}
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
