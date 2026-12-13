/**
 * The hub's eMMC wear on the Hub screen: its gauge in words, a bar, and its
 * spare blocks and write rate (FlashRow.swift). See docs/API.md, flash.
 */

import type { FlashHealth } from '@bedussi/hub-client';
import { StyleSheet, View } from 'react-native';

import { Row } from '@/components/Row';
import { T } from '@/components/Text';
import { useTheme } from '@/design';

import { flashDetail, flashWear } from './format';
import { systemGreen } from './UpdatePanel';

/** Theme.nap. */
const amber = '#FAC266';

export function flashColor(level: FlashHealth['level'], scheme: 'light' | 'dark', warm: string) {
  return level === 'worn' ? warm : level === 'aging' ? amber : systemGreen(scheme);
}

export function FlashRow({ flash }: { flash: FlashHealth }) {
  const { colors, scheme } = useTheme();
  const color = flashColor(flash.level, scheme, colors.warm);
  const fill = Math.min(flash.wearStep ?? 0, 10) / 10;
  const detail = flashDetail(flash);
  return (
    <View accessible accessibilityLabel={`Flash, ${flashWear(flash.wearStep)}. ${detail}`}>
      <Row
        title="Flash"
        subtitle={detail || null}
        trailing={
          <T style={{ fontVariant: ['tabular-nums'] }} color={flash.level === 'good' ? undefined : color}>
            {flashWear(flash.wearStep)}
          </T>
        }
      />
      <View style={[styles.track, { backgroundColor: colors.line }]}>
        <View style={[styles.fill, { width: `${Math.max(fill, 0.02) * 100}%`, backgroundColor: color }]} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  track: { height: 4, borderRadius: 2, overflow: 'hidden', marginTop: 6, marginBottom: 14 },
  fill: { height: 4, borderRadius: 2 },
});
