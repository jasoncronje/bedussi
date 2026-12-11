/**
 * A page in the desktop layout's content column (mockup A): the sky at the
 * top, a breadcrumb back to its section, a large title, whatever goes on the
 * right, then the page.
 *
 * Every page sits in the same frame: `pageFrame` wide at most, centred in
 * the content area, so the title and the page's left edge stay put from page
 * to page. A wide page (Bed, Nights, Hub) fills the frame; a page of rows
 * (Settings, Temperature, a sheet) is `readingWidth` wide, left-aligned in
 * the frame, with its title line as wide as its rows.
 */

import { router, usePathname, type Href } from 'expo-router';
import type { ReactNode, RefObject } from 'react';
import { Pressable, ScrollView, StyleSheet, View, type ScrollViewInstance } from 'react-native';

import { T } from '@/components/Text';
import { moods, type Mood } from '@/design';

import { sectionOf, sections } from './sections';
import { DGround, dtext } from './ui';

export interface Crumb {
  label: string;
  href?: Href;
  /** In place of following `href`: a page inside a sheet going back to the sheet's own. */
  onPress?: () => void;
}

/** The section a path belongs to, when it is not that section's own page. */
export function crumbFor(path: string): Crumb | null {
  const own = sections.find((s) => s.href === path);
  if (own) return null;
  const parent = sectionOf(path);
  return parent && parent.href !== '/' ? { label: parent.label, href: parent.href } : { label: 'Back' };
}

/** The frame every desktop page sits in, centred in the content area. */
export const pageFrame = 1120;

/** A page of rows: lines a reader can follow across, as the Bed page's Tonight panel. */
export const readingWidth = 680;

/** The content area's side gutters (styles.content). */
export const pageGutter = 36;

export function DesktopPage({
  title,
  crumb,
  trailing,
  meta,
  mood = moods.neutral,
  groundHeight = 520,
  groundAt,
  groundSpread,
  width = pageFrame,
  scrollRef,
  onContentSizeChange,
  children,
}: {
  title?: ReactNode;
  /** Defaults to the path's section; null for none. */
  crumb?: Crumb | null;
  trailing?: ReactNode;
  /** Quiet text on the right of the title, like the date. */
  meta?: string;
  mood?: Mood;
  groundHeight?: number;
  groundAt?: string;
  groundSpread?: string;
  /** How wide the page is inside the frame, from its left edge: `pageFrame` (the default) or `readingWidth`. */
  width?: number;
  /** For a page that scrolls itself, like the log that follows its newest line. */
  scrollRef?: RefObject<ScrollViewInstance | null>;
  onContentSizeChange?: () => void;
  children: ReactNode;
}) {
  const path = usePathname();
  const back = crumb === undefined ? crumbFor(path) : crumb;
  return (
    <ScrollView ref={scrollRef} style={styles.fill} contentContainerStyle={styles.content} onContentSizeChange={onContentSizeChange}>
      <DGround mood={mood} height={groundHeight} at={groundAt} spread={groundSpread} />
      <View style={styles.frame}>
        <View style={[styles.column, { maxWidth: width }]}>
          {title !== undefined || trailing || meta ? (
            <View style={styles.head}>
              {back ? (
                <>
                  <Pressable
                    onPress={() => (back.onPress ? back.onPress() : back.href ? router.navigate(back.href) : router.canGoBack() ? router.back() : router.navigate('/'))}
                    accessibilityRole="link"
                  >
                    {({ hovered }: { hovered?: boolean }) => (
                      <T style={dtext(14, 'medium', 20)} tone={hovered ? 'ink' : 'dim'}>
                        {back.label}
                      </T>
                    )}
                  </Pressable>
                  <T style={dtext(14, 'regular', 20)} tone="faint">
                    /
                  </T>
                </>
              ) : null}
              {typeof title === 'string' ? (
                <T style={[dtext(28, 'semibold', 34), { letterSpacing: -0.4 }]} accessibilityRole="header" numberOfLines={1}>
                  {title}
                </T>
              ) : (
                title
              )}
              <View style={{ flex: 1 }} />
              {meta ? (
                <T style={[dtext(14, 'medium', 20), { fontVariant: ['tabular-nums'] }]} tone="dim">
                  {meta}
                </T>
              ) : null}
              {trailing}
            </View>
          ) : null}
          {children}
        </View>
      </View>
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  content: { paddingHorizontal: pageGutter, paddingTop: 26, paddingBottom: 48, minHeight: '100%' },
  frame: { width: '100%', maxWidth: pageFrame, alignSelf: 'center' },
  column: { width: '100%' },
  head: { flexDirection: 'row', alignItems: 'center', gap: 14, minHeight: 40, marginBottom: 18 },
});
