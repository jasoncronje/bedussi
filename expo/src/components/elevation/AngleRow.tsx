/**
 * One angle of the Base with a key either side: a degree a tap, stopping
 * at 0 and the limit. While the Base is somewhere else, it says where (AngleRow.swift).
 */

import { View } from 'react-native';

import { numeral, useTheme } from '@/design';

import { GlassKey } from '../Controls';
import { Row } from '../Row';
import { T } from '../Text';

export function AngleRow({
  name,
  target,
  current,
  limit,
  showsLine = true,
  set,
}: {
  name: string;
  target: number;
  current?: number | null;
  limit: number;
  showsLine?: boolean;
  set: (angle: number) => void;
}) {
  const { colors } = useTheme();
  const shown = Math.round(target);
  const isElsewhere = current != null && Math.round(current) !== shown;
  return (
    <Row
      title={name}
      subtitle={isElsewhere ? `At ${Math.round(current)}°` : null}
      showsLine={showsLine}
      minHeight={72}
      trailing={
        <View style={{ flexDirection: 'row', alignItems: 'center' }}>
          <GlassKey symbol="minus" label={`${name} lower`} size={44} disabled={target <= 0} onPress={() => set(Math.max(0, Math.round(target) - 1))} />
          <T style={[numeral(28), { width: 64, textAlign: 'center', color: colors.ink }]} accessibilityLabel={`${name} ${shown} degrees`}>
            {`${shown}°`}
          </T>
          <GlassKey symbol="plus" label={`${name} higher`} size={44} disabled={target >= limit} onPress={() => set(Math.min(limit, Math.round(target) + 1))} />
        </View>
      }
    />
  );
}
