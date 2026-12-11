/**
 * Rows and the pieces around them: Hairline, Row, RowValue, SectionLabel,
 * SectionHeader and the action word (ActionStyle).
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import { router, type Href } from 'expo-router';
import type { ReactNode } from 'react';
import { ActivityIndicator, Pressable, StyleSheet, View, type StyleProp, type ViewStyle } from 'react-native';

import { iconForSymbol, radii, sizes, spacing, useTheme } from '@/design';

import { Tap } from './Press';
import { Caps, T } from './Text';

/** A line one device pixel thick. */
export function Hairline({ style }: { style?: StyleProp<ViewStyle> }) {
  const { colors } = useTheme();
  return <View style={[{ height: StyleSheet.hairlineWidth, backgroundColor: colors.line }, style]} />;
}

/** One line of a list: a title, an optional second line, and something on the right. */
export function Row({
  title,
  subtitle,
  icon,
  showsLine = true,
  trailing,
  minHeight = sizes.row,
  titleColor,
  fitsOneLine = false,
}: {
  title: string;
  subtitle?: string | null;
  /** An SF Symbol name, drawn as its Ionicon. */
  icon?: string;
  showsLine?: boolean;
  trailing?: ReactNode;
  minHeight?: number;
  titleColor?: string;
  /** Keeps the title and the second line to one line each: a little smaller first, then cut in the middle (long version strings). */
  fitsOneLine?: boolean;
}) {
  const { colors } = useTheme();
  const fit = fitsOneLine ? ({ numberOfLines: 1, ellipsizeMode: 'middle', adjustsFontSizeToFit: true, minimumFontScale: 0.8 } as const) : {};
  return (
    <View>
      {showsLine && <Hairline />}
      <View style={[styles.row, { minHeight }]}>
        {icon ? <Ionicons name={iconForSymbol(icon)} size={19} color={colors.dim} style={styles.icon} /> : null}
        <View style={styles.titles}>
          <T color={titleColor} {...fit}>
            {title}
          </T>
          {subtitle ? (
            <T variant="subheadline" tone="dim" {...fit}>
              {subtitle}
            </T>
          ) : null}
        </View>
        {trailing}
      </View>
    </View>
  );
}

/** A row that opens something: tapping anywhere on it. */
export function LinkRow({ href, onPress, value, ...row }: Parameters<typeof Row>[0] & { href?: Href; onPress?: () => void; value?: string | null }) {
  return (
    <Tap onPress={onPress ?? (() => href && router.push(href))} pressedOpacity={0.55} accessibilityRole="button">
      <Row {...row} trailing={row.trailing ?? <RowValue text={value} />} />
    </Tap>
  );
}

/** The right side of a row that opens something: a value and a chevron. */
export function RowValue({ text: value, chevron = 'chevron.right' }: { text?: string | null; chevron?: 'chevron.right' | 'chevron.down' }) {
  const { colors } = useTheme();
  return (
    <View style={styles.value}>
      {value ? (
        <T tone="dim" style={{ fontVariant: ['tabular-nums'] }}>
          {value}
        </T>
      ) : null}
      <Ionicons name={iconForSymbol(chevron)} size={15} color={colors.faint} />
    </View>
  );
}

/** The label that starts a group of rows. */
export function SectionLabel({ children }: { children: string }) {
  return (
    <View style={styles.sectionLabel} accessibilityRole="header">
      <Caps>{children}</Caps>
    </View>
  );
}

/** The first line of a section on Bed: its name, and a chevron into its own screen. */
export function SectionHeader({ title, href, trailing }: { title: string; href: Href; trailing?: ReactNode }) {
  const { colors } = useTheme();
  return (
    <Pressable onPress={() => router.push(href)} style={styles.header} accessibilityRole="header" accessibilityLabel={title}>
      <Caps>{title}</Caps>
      <View style={{ flex: 1 }} />
      {trailing ?? <Ionicons name="chevron-forward" size={15} color={colors.faint} />}
    </Pressable>
  );
}

/** A word that does something, on the right of a row (ActionStyle.swift). */
export function Action({
  title,
  onPress,
  disabled,
  busy,
  tone,
}: {
  title: string;
  onPress: () => void;
  disabled?: boolean;
  busy?: boolean;
  tone?: 'warm';
}) {
  const { colors } = useTheme();
  return (
    <Tap onPress={onPress} disabled={disabled} style={styles.actionHit} accessibilityRole="button" accessibilityLabel={title}>
      <View style={[styles.action, { backgroundColor: colors.key }]}>
        {busy ? <ActivityIndicator size="small" color={colors.dim} /> : null}
        <T variant="subheadline" weight="semibold" color={disabled ? colors.faint : tone === 'warm' ? colors.warm : colors.ink}>
          {title}
        </T>
      </View>
    </Tap>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.rowGap },
  icon: { width: sizes.rowIcon, textAlign: 'center' },
  titles: { flex: 1, gap: spacing.rowLines, paddingVertical: 6 },
  value: { flexDirection: 'row', alignItems: 'center', gap: spacing.valueGap, flexShrink: 1 },
  sectionLabel: { paddingTop: spacing.sectionTop, paddingBottom: spacing.sectionBottom, paddingLeft: spacing.sectionLeading },
  header: { flexDirection: 'row', alignItems: 'center', minHeight: sizes.sectionHeader },
  actionHit: { minHeight: sizes.tap, justifyContent: 'center' },
  action: {
    minHeight: sizes.action,
    paddingHorizontal: spacing.actionX,
    borderRadius: radii.action,
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
  },
});

