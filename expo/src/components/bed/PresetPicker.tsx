/** The Base positions as keys, each with its symbol. Tapping one moves the Base there (PresetPicker.swift). */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { BasePreset, HubState } from '@bedussi/hub-client';
import { Pressable, StyleSheet, View } from 'react-native';

import { iconForSymbol, radii, useTheme } from '@/design';

import * as Haptics from '../haptics';
import { currentPreset, presetSymbol } from '../model';
import { T } from '../Text';

export function PresetPicker({ state, onMove }: { state: HubState; onMove: (preset: BasePreset) => void }) {
  const { colors } = useTheme();
  const current = currentPreset(state);
  return (
    <View style={styles.row}>
      {state.presets.slice(0, 4).map((preset) => {
        const isOn = preset.id === current?.id;
        return (
          <Pressable
            key={preset.id}
            style={styles.item}
            onPress={() => {
              Haptics.lightImpact();
              onMove(preset);
            }}
            accessibilityRole="button"
            accessibilityLabel={preset.name}
            accessibilityState={{ selected: isOn }}
          >
            <View style={[styles.key, { backgroundColor: isOn ? colors.ink : colors.key }]}>
              <Ionicons name={iconForSymbol(presetSymbol(preset))} size={22} color={isOn ? colors.background : colors.ink} />
            </View>
            <T variant="subheadline" weight={isOn ? 'semibold' : 'regular'} tone={isOn ? 'ink' : 'dim'}>
              {preset.name}
            </T>
          </Pressable>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', gap: 8 },
  item: { flex: 1, alignItems: 'center', gap: 10 },
  key: { alignSelf: 'stretch', minHeight: 52, borderRadius: radii.card, alignItems: 'center', justifyContent: 'center' },
});
