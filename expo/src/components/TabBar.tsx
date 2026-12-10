/**
 * The tab bar, as iOS 26 floats it: a glass capsule at the bottom with Bed
 * and Sleep; the chosen tab sits in its own lighter capsule.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { TabListProps, TabTriggerSlotProps } from 'expo-router/ui';
import { Pressable, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { iconForSymbol, useTheme } from '@/design';

import { Glass } from './Glass';
import * as Haptics from './haptics';
import { T } from './Text';

export function TabButton({ symbol, label, isFocused, ref: _ref, ...props }: TabTriggerSlotProps & { symbol: string; label: string }) {
  const { colors, scheme } = useTheme();
  return (
    <Pressable
      {...props}
      onPress={(e) => {
        if (!isFocused) Haptics.selection();
        props.onPress?.(e);
      }}
      style={[styles.tab, isFocused && { backgroundColor: scheme === 'dark' ? 'rgba(255,255,255,0.14)' : 'rgba(0,0,0,0.07)' }]}
      accessibilityRole="tab"
      accessibilityState={{ selected: isFocused }}
      accessibilityLabel={label}
    >
      <Ionicons name={iconForSymbol(symbol)} size={24} color={isFocused ? colors.ink : colors.dim} />
      <T variant="caption2" weight="semibold" color={isFocused ? colors.ink : colors.dim}>
        {label}
      </T>
    </Pressable>
  );
}

/** The floating capsule; the slot of `<TabList asChild>`, so it takes the list's props. */
export function TabBarFrame({ children, style: _style, asChild: _asChild, ...props }: TabListProps) {
  const insets = useSafeAreaInsets();
  return (
    <View {...props} style={[styles.wrap, { bottom: insets.bottom + 12 }]} pointerEvents="box-none">
      <Glass radius={32} style={styles.bar}>
        {children}
      </Glass>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { position: 'absolute', left: 0, right: 0, alignItems: 'center' },
  bar: { flexDirection: 'row', padding: 4, borderRadius: 32 },
  tab: { width: 96, height: 54, borderRadius: 27, alignItems: 'center', justifyContent: 'center', gap: 2 },
});

export const TabSpacer = () => <View style={{ height: 8 }} />;
