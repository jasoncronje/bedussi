/** The wide ink button that moves pairing forward (OnboardingView, ManualPairSheet). */

import Ionicons from '@expo/vector-icons/Ionicons';
import { ActivityIndicator, StyleSheet, View } from 'react-native';

import { iconForSymbol, useTheme } from '@/design';

import { KeyPress } from '../Press';
import { T } from '../Text';

export function PairButton({ title, symbol, busy, disabled, onPress }: { title: string; symbol?: string; busy?: boolean; disabled?: boolean; onPress: () => void }) {
  const { colors } = useTheme();
  return (
    <KeyPress onPress={onPress} disabled={disabled} radius={12} accessibilityRole="button" accessibilityLabel={title}>
      <View style={[styles.button, { backgroundColor: colors.ink }]}>
        {busy ? <ActivityIndicator color={colors.background} /> : symbol ? <Ionicons name={iconForSymbol(symbol)} size={20} color={colors.background} /> : null}
        <T variant="headline" tone="background">
          {title}
        </T>
      </View>
    </KeyPress>
  );
}

const styles = StyleSheet.create({
  button: { minHeight: 56, borderRadius: 12, flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 10 },
});
