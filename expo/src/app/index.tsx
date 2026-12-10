import Ionicons from '@expo/vector-icons/Ionicons';
import { ScrollView, StyleSheet, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import {
  caps,
  icon,
  moodForTemperature,
  numeral,
  radii,
  sizes,
  skyColors,
  spacing,
  temperatureColor,
  text,
  toHex,
  useTheme,
  type SFSymbol,
} from '@/design';

/**
 * Placeholder home: proves the scaffold renders with the design tokens in
 * light and dark. Real screens (temperature, profiles, alarms...) come later.
 */
export default function Home() {
  const { scheme, colors } = useTheme();
  const level = -30;
  const sky = skyColors(moodForTemperature(level), scheme);

  const rows: { title: string; subtitle: string; symbol: SFSymbol }[] = [
    { title: 'Bed', subtitle: 'Not paired yet', symbol: 'bed.double.fill' },
    { title: 'Hub', subtitle: 'Connects in a later build', symbol: 'server.rack' },
    { title: 'Pair', subtitle: 'Scan the hub QR code', symbol: 'qrcode.viewfinder' },
  ];

  return (
    <SafeAreaView style={[styles.fill, { backgroundColor: colors.background }]}>
      <ScrollView contentContainerStyle={styles.scroll} showsVerticalScrollIndicator={false}>
        <View style={styles.column}>
          <Text style={[text('largeTitle', 'bold'), { color: colors.ink }]}>Bedussi</Text>
          <Text style={[text('subheadline'), { color: colors.dim, marginTop: 4 }]}>
            Android and web scaffold
          </Text>

          <Text style={[caps, styles.sectionLabel, { color: colors.dim }]}>Temperature</Text>
          <View style={[styles.panel, { backgroundColor: colors.key }]}>
            <Text style={[numeral(88, 'semibold'), { color: temperatureColor(level, colors) }]}>
              {level}
            </Text>
            <View style={styles.swatches}>
              {sky.map((color, index) => (
                <View key={index} style={[styles.swatch, { backgroundColor: toHex(color) }]} />
              ))}
            </View>
          </View>

          <Text style={[caps, styles.sectionLabel, { color: colors.dim }]}>Setup</Text>
          <View style={[styles.panel, { backgroundColor: colors.key }]}>
            {rows.map((row, index) => (
              <View key={row.title}>
                {index > 0 && <View style={[styles.hairline, { backgroundColor: colors.line }]} />}
                <View style={styles.row}>
                  <Ionicons name={icon(row.symbol)} size={20} color={colors.dim} style={styles.rowIcon} />
                  <View style={styles.rowText}>
                    <Text style={[text('body'), { color: colors.ink }]}>{row.title}</Text>
                    <Text style={[text('subheadline'), { color: colors.dim }]}>{row.subtitle}</Text>
                  </View>
                  <Ionicons name={icon('chevron.right')} size={14} color={colors.faint} />
                </View>
              </View>
            ))}
          </View>
        </View>
      </ScrollView>
    </SafeAreaView>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  scroll: {
    paddingHorizontal: spacing.screenGutter,
    paddingTop: spacing.screenTop,
    paddingBottom: spacing.screenBottom,
    alignItems: 'center',
  },
  column: { width: '100%', maxWidth: sizes.screenMaxWidth },
  sectionLabel: {
    paddingTop: spacing.sectionTop,
    paddingBottom: spacing.sectionBottom,
    paddingLeft: spacing.sectionLeading,
  },
  // Glass is a later task; a flat fill stands in for it.
  panel: {
    borderRadius: radii.panel,
    paddingHorizontal: spacing.panelX,
    paddingVertical: spacing.panelY,
  },
  swatches: { flexDirection: 'row', gap: spacing.valueGap, paddingBottom: spacing.panelY },
  swatch: { flex: 1, height: 24, borderRadius: radii.action },
  hairline: { height: StyleSheet.hairlineWidth },
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.rowGap, minHeight: sizes.row },
  rowIcon: { width: sizes.rowIcon, textAlign: 'center' },
  rowText: { flex: 1, gap: spacing.rowLines },
});
