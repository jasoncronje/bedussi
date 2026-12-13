import { Pressable, StyleSheet, View } from 'react-native';

import { useDesktopScale } from '@/desktop/useDesktop';
import { useTheme } from '@/design';
import { orderedWeekdays, weekdayName } from '@/design/format';

import * as Haptics from './haptics';
import { T } from './Text';

export function WeekdayPicker({ weekdays, onChange }: { weekdays: number[]; onChange: (days: number[]) => void }) {
  const desk = useDesktopScale();
  const { colors } = useTheme();
  return (
    <View style={[styles.weekdays, desk && styles.deskWeekdays]}>
      {orderedWeekdays.map((day) => {
        const isOn = weekdays.includes(day);
        return (
          <Pressable
            key={day}
            style={styles.weekday}
            onPress={() => {
              Haptics.selection();
              onChange(isOn ? weekdays.filter((d) => d !== day) : [...weekdays, day].sort());
            }}
            accessibilityRole="button"
            accessibilityLabel={weekdayName(day)}
            accessibilityState={{ selected: isOn }}
          >
            <T weight={isOn ? 'semibold' : 'regular'} tone={isOn ? 'ink' : 'faint'}>
              {weekdayName(day).charAt(0)}
            </T>
            <View style={[styles.dot, { backgroundColor: isOn ? colors.ink : 'transparent' }]} />
          </Pressable>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  weekdays: { flexDirection: 'row', paddingTop: 8, paddingBottom: 24 },
  deskWeekdays: { width: 420, alignSelf: 'center' },
  weekday: { flex: 1, minHeight: 44, alignItems: 'center', justifyContent: 'center', gap: 6 },
  dot: { width: 4, height: 4, borderRadius: 2 },
});
