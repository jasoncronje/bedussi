/**
 * The desktop layout's small parts (mockup A): panels with a title line,
 * rows, action words, status dots and the sky at the top of a page. Flat
 * hairlines, 12 pt corners at most, square keys, Inter; web only.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import { router, type Href } from 'expo-router';
import type { ReactNode } from 'react';
import { ActivityIndicator, Pressable, StyleSheet, View, type StyleProp, type TextStyle, type ViewStyle } from 'react-native';

import { Glass } from '@/components/Glass';
import { T } from '@/components/Text';
import { fontFamilies, skyColors, toHex, useTheme, type Mood, type Weight } from '@/design';

/** Inter at a desktop size: `dtext(14)`, `dtext(15, 'semibold')`. */
export function dtext(size: number, weight: Weight = 'regular', lineHeight = Math.round(size * 1.42)): TextStyle {
  return { fontFamily: fontFamilies[weight], fontSize: size, lineHeight };
}

export const tabular: TextStyle = { fontVariant: ['tabular-nums'] };

/** The few colours the desktop layout adds to the palette. */
export function useDesk() {
  const { scheme, colors } = useTheme();
  const dark = scheme === 'dark';
  return {
    scheme,
    colors,
    /** The fill behind an action word or a preset, lighter than the phone's. */
    key: dark ? 'rgba(255,255,255,0.08)' : 'rgba(0,0,0,0.055)',
    hover: dark ? 'rgba(255,255,255,0.12)' : 'rgba(0,0,0,0.085)',
    good: dark ? '#30d158' : '#28a745',
    dim: dark ? 'rgba(235,235,245,0.6)' : 'rgba(60,60,67,0.62)',
    /**
     * A number or its label while it's off (the hero's Off, Tonight's other
     * phases): grey enough to read as off, solid so it passes WCAG AA for
     * small text, 4.5:1 and more on the page's ground and on a panel
     * (light 4.6:1 on the sky's grey, 5.0:1 on a panel; dark 5.1:1 or more).
     * The dim colour is 3.1 to 3.4:1 in light mode.
     */
    off: dark ? '#98989D' : '#6E6E73',
  };
}

/** A glass panel with a title line (and a chevron when the title opens a page). */
export function DPanel({
  title,
  href,
  trailing,
  children,
  style,
}: {
  title?: string;
  href?: Href;
  trailing?: ReactNode;
  children?: ReactNode;
  style?: StyleProp<ViewStyle>;
}) {
  const { colors } = useTheme();
  const head = title ? (
    <View style={styles.title}>
      <T style={dtext(15, 'semibold', 20)}>{title}</T>
      <View style={{ flex: 1 }} />
      {trailing ?? (href ? <Ionicons name="chevron-forward" size={14} color={colors.faint} /> : null)}
    </View>
  ) : null;
  return (
    <Glass style={[styles.panel, style]}>
      {head && href ? (
        <Pressable onPress={() => router.push(href)} accessibilityRole="link" accessibilityLabel={title}>
          {head}
        </Pressable>
      ) : (
        head
      )}
      {title ? <View style={[styles.hair, { backgroundColor: colors.line }]} /> : null}
      {children}
    </Glass>
  );
}

/** One line in a panel: title, an optional second line, something on the right. */
export function DRow({
  title,
  subtitle,
  trailing,
  first,
  onPress,
  titleStyle,
}: {
  title: ReactNode;
  subtitle?: ReactNode;
  trailing?: ReactNode;
  first?: boolean;
  onPress?: () => void;
  titleStyle?: StyleProp<TextStyle>;
}) {
  const { colors } = useTheme();
  const body = (
    <View style={[styles.row, !first && { borderTopWidth: StyleSheet.hairlineWidth, borderTopColor: colors.line }]}>
      <View style={{ flex: 1, gap: 1 }}>
        {typeof title === 'string' ? <T style={[dtext(14, 'regular', 20), titleStyle]}>{title}</T> : title}
        {subtitle ? (
          <T style={[dtext(12, 'regular', 16), tabular]} tone="dim">
            {subtitle}
          </T>
        ) : null}
      </View>
      {trailing}
    </View>
  );
  if (!onPress) return body;
  return (
    <Pressable onPress={onPress} accessibilityRole="button">
      {body}
    </Pressable>
  );
}

/** A word that does something: a flat key-coloured box, 30 tall. */
export function Act({
  title,
  onPress,
  disabled,
  busy,
  tone,
  primary,
}: {
  title: string;
  onPress: () => void;
  disabled?: boolean;
  busy?: boolean;
  tone?: 'warm' | 'red';
  primary?: boolean;
}) {
  const desk = useDesk();
  const { colors } = desk;
  const ink = disabled ? colors.faint : primary ? colors.background : tone === 'warm' ? colors.warm : tone === 'red' ? colors.red : colors.ink;
  return (
    <Pressable
      onPress={onPress}
      disabled={disabled || busy}
      accessibilityRole="button"
      accessibilityLabel={title}
      style={({ pressed, hovered }: { pressed: boolean; hovered?: boolean }) => [
        styles.act,
        { backgroundColor: primary ? colors.ink : hovered && !disabled ? desk.hover : desk.key, opacity: pressed ? 0.6 : 1 },
      ]}
    >
      {busy ? <ActivityIndicator size="small" color={colors.dim} /> : null}
      <T style={dtext(13, 'semibold', 18)} color={ink}>
        {title}
      </T>
    </Pressable>
  );
}

/** A status dot: green, red, or faint when not known. */
export function Dot({ ok, size = 7 }: { ok: boolean | null | undefined; size?: number }) {
  const desk = useDesk();
  const color = ok === true ? desk.good : ok === false ? desk.colors.red : desk.colors.faint;
  return <View style={{ width: size, height: size, borderRadius: size / 2, backgroundColor: color }} accessibilityElementsHidden importantForAccessibility="no" />;
}

/** Small uppercase label (mockup .caps). */
export function DCaps({ children, style }: { children: ReactNode; style?: StyleProp<TextStyle> }) {
  return (
    <T style={[dtext(11, 'bold', 14), { letterSpacing: 1.1, textTransform: 'uppercase' }, style]} tone="dim">
      {children}
    </T>
  );
}

/**
 * The page's sky: the mood's colours in a soft radial glow from the top,
 * scrolling with the page (mockup .ground). Still; it changes only when the
 * mood does.
 */
export function DGround({ mood, height = 700, at = '50% 0%', spread = '62% 78%' }: { mood: Mood; height?: number; at?: string; spread?: string }) {
  const { scheme } = useTheme();
  if (mood.strength <= 0) return null;
  const [c1, c2, c3] = skyColors(mood, scheme).map(toHex);
  const image = `radial-gradient(${spread} at ${at}, ${c3} 0%, ${c2} 34%, ${c1} 66%, transparent 100%)`;
  return (
    <View
      pointerEvents="none"
      style={[styles.ground, { height, opacity: scheme === 'dark' ? 0.6 : 0.75 }, { backgroundImage: image } as ViewStyle]}
    />
  );
}

export function Loading() {
  const { colors } = useTheme();
  return <ActivityIndicator color={colors.dim} style={{ marginTop: 80 }} />;
}

export function Empty({ children }: { children: string }) {
  return (
    <T tone="dim" style={[dtext(14), { paddingVertical: 14 }]}>
      {children}
    </T>
  );
}

const styles = StyleSheet.create({
  panel: { paddingHorizontal: 20, paddingBottom: 8 },
  title: { flexDirection: 'row', alignItems: 'center', height: 44 },
  hair: { height: StyleSheet.hairlineWidth },
  row: { flexDirection: 'row', alignItems: 'center', gap: 12, minHeight: 48, paddingVertical: 6 },
  act: { height: 30, paddingHorizontal: 12, borderRadius: 8, flexDirection: 'row', alignItems: 'center', gap: 6 },
  ground: { position: 'absolute', top: 0, left: 0, right: 0 },
});
