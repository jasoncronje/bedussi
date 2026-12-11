/**
 * The frame every screen sits in (Screen.swift): the sky, side margins and
 * a scroll. A title makes it a pushed screen, with a round glass back key
 * and the title in the middle of the bar, as iOS 26 draws a navigation bar.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import { router } from 'expo-router';
import type { ComponentProps, ReactElement, ReactNode } from 'react';
import { Pressable, ScrollView, StyleSheet, View, type RefreshControlProps } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { DesktopPage, pageFrame, readingWidth } from '@/desktop/DesktopPage';
import { useDesk } from '@/desktop/ui';
import { useDesktop, useDesktopScale } from '@/desktop/useDesktop';
import { moods, sizes, spacing, useTheme, type Mood } from '@/design';

import { Glass } from './Glass';
import { KeyPress } from './Press';
import { Ground } from './Sky';
import { T } from './Text';

/** Room the floating tab bar takes at the bottom of a tab's screen. */
export const tabBarSpace = 88;

/** How far a bar key's shadow reaches below the bar (Glass: 10 down, 28 blur). */
const shadowRoom = 40;

export function Screen({
  title,
  mood = moods.neutral,
  clear = false,
  maxWidth = sizes.screenMaxWidth,
  header,
  trailing,
  inTabs = false,
  refreshControl,
  desktopWide = false,
  children,
}: {
  title?: string;
  mood?: Mood;
  /** Leaves the ground to the caller, for a screen that draws its own. */
  clear?: boolean;
  maxWidth?: number;
  /** A tab's own top bar (the profile toolbar) in place of the title bar. */
  header?: ReactNode;
  /** Something on the right of the title bar. */
  trailing?: ReactNode;
  inTabs?: boolean;
  refreshControl?: ReactElement<RefreshControlProps>;
  /** In the desktop layout, the whole page frame rather than a column of rows (a page that lays itself out in two columns). */
  desktopWide?: boolean;
  children: ReactNode;
}) {
  const insets = useSafeAreaInsets();
  // The web's desktop layout: the page in the content column beside the
  // sidebar, with a large title and no back key (always false on native).
  const desktop = useDesktop();
  if (desktop && !header) {
    return (
      <DesktopPage title={title} trailing={trailing} mood={clear ? moods.off : mood} width={desktopWide ? pageFrame : readingWidth}>
        {children}
      </DesktopPage>
    );
  }
  return (
    <View style={styles.fill}>
      {!clear && <Ground mood={mood} />}
      {/* The bar's box runs on under the top of the scroll (pointer events
          pass through) and draws above it: on Android a key's shadow is cut
          off at the box's edge and painted over by the scroll's content,
          which showed as a square shadow around the gear on a white ground. */}
      <View pointerEvents="box-none" style={[styles.header, { paddingTop: insets.top }]}>{header ?? (title !== undefined ? <TitleBar title={title} trailing={trailing} /> : null)}</View>
      <ScrollView
        style={styles.fill}
        contentContainerStyle={[
          styles.content,
          { paddingBottom: spacing.screenBottom + (inTabs ? tabBarSpace : 0) + insets.bottom },
        ]}
        showsVerticalScrollIndicator={false}
        keyboardShouldPersistTaps="handled"
        refreshControl={refreshControl}
      >
        <View style={[styles.column, { maxWidth }]}>{children}</View>
      </ScrollView>
    </View>
  );
}

/** A round glass key with a symbol, for the bars. */
export function BarKey({ symbol, label, onPress }: { symbol: ComponentProps<typeof Ionicons>['name']; label: string; onPress: () => void }) {
  const { colors } = useTheme();
  const desk = useDesk();
  // The desktop layout: a flat square key beside the page's title, as its night steps.
  if (useDesktopScale()) {
    return (
      <Pressable
        onPress={onPress}
        accessibilityRole="button"
        accessibilityLabel={label}
        style={({ hovered }: { hovered?: boolean }) => [styles.deskKey, { backgroundColor: hovered ? desk.hover : desk.key }]}
      >
        <Ionicons name={symbol} size={17} color={colors.ink} />
      </Pressable>
    );
  }
  return (
    <KeyPress onPress={onPress} radius={22} accessibilityRole="button" accessibilityLabel={label} hitSlop={6}>
      <Glass radius={22} style={styles.barKey}>
        <Ionicons name={symbol} size={22} color={colors.ink} />
      </Glass>
    </KeyPress>
  );
}

export function TitleBar({ title, trailing }: { title: string; trailing?: ReactNode }) {
  return (
    <View style={styles.bar}>
      <BarKey symbol="chevron-back" label="Back" onPress={() => (router.canGoBack() ? router.back() : router.replace('/'))} />
      <T variant="headline" style={styles.title} numberOfLines={1} accessibilityRole="header">
        {title}
      </T>
      <View style={styles.barKey}>{trailing}</View>
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  header: { zIndex: 1, paddingBottom: shadowRoom, marginBottom: -shadowRoom },
  content: { paddingHorizontal: spacing.screenGutter, paddingTop: spacing.screenTop, alignItems: 'center' },
  column: { width: '100%' },
  bar: { height: 60, flexDirection: 'row', alignItems: 'center', paddingHorizontal: 16, gap: 12 },
  barKey: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  deskKey: { width: 32, height: 32, borderRadius: 8, alignItems: 'center', justifyContent: 'center' },
  title: { flex: 1, textAlign: 'center' },
});
