/**
 * A sheet from the bottom, as SwiftUI's .sheet with a NavigationStack: the
 * title in the middle, Cancel as a round glass key on the left and the
 * confirming action on the right. Its ground is the sky, like a Screen.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { ReactNode } from 'react';
import { KeyboardAvoidingView, Modal, Pressable, ScrollView, StyleSheet, View, useWindowDimensions } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { DesktopPage, readingWidth } from '@/desktop/DesktopPage';
import { Act, dtext } from '@/desktop/ui';
import { useDesktop } from '@/desktop/useDesktop';
import { moods, useTheme, type Mood } from '@/design';

import { Glass } from './Glass';
import { KeyPress } from './Press';
import { Ground } from './Sky';
import { T } from './Text';

export function Sheet({
  visible,
  title,
  onCancel,
  confirm,
  children,
  height,
  mood = moods.neutral,
  scroll = true,
}: {
  visible: boolean;
  title: string;
  onCancel: () => void;
  /** The confirming action on the right, if any. */
  confirm?: { title: string; onPress: () => void; disabled?: boolean };
  children: ReactNode;
  /** A fixed height, like `.presentationDetents([.height(340)])`; otherwise nearly full. */
  height?: number;
  mood?: Mood;
  scroll?: boolean;
}) {
  const { colors } = useTheme();
  const insets = useSafeAreaInsets();
  const window = useWindowDimensions();
  const sheetHeight = height ? height + insets.bottom : window.height - insets.top - 12;
  // The web's desktop layout: a dialog in the middle of the window, not a
  // sheet from the bottom (always false on native).
  const desktop = useDesktop();
  if (desktop) {
    return (
      <Modal visible={visible} transparent animationType="fade" onRequestClose={onCancel}>
        <Pressable style={[StyleSheet.absoluteFill, styles.scrim]} onPress={onCancel} accessibilityLabel="Close" />
        <View style={styles.center} pointerEvents="box-none">
          <View style={[styles.dialog, { backgroundColor: colors.background, borderColor: colors.line, maxHeight: window.height * 0.86 }]}>
            <Ground mood={mood} />
            <View style={[styles.deskBar, { borderBottomColor: colors.line }]}>
              <T style={[dtext(17, 'semibold', 22), { flex: 1 }]} numberOfLines={1} accessibilityRole="header">
                {title}
              </T>
              <Act title="Cancel" onPress={onCancel} />
              {confirm ? <Act title={confirm.title} onPress={confirm.onPress} disabled={confirm.disabled} primary /> : null}
            </View>
            {scroll ? (
              <ScrollView contentContainerStyle={[styles.content, styles.deskContent, { paddingBottom: 24 }]} keyboardShouldPersistTaps="handled">
                {children}
              </ScrollView>
            ) : (
              <View style={[styles.content, styles.deskContent, { flex: 1, paddingBottom: 16 }]}>{children}</View>
            )}
          </View>
        </View>
      </Modal>
    );
  }

  return (
    <Modal visible={visible} transparent animationType="slide" onRequestClose={onCancel} statusBarTranslucent navigationBarTranslucent>
      <KeyboardAvoidingView behavior="padding" style={styles.fill}>
        <Pressable style={[styles.fill, styles.scrim]} onPress={onCancel} accessibilityLabel="Close" />
        <View style={[styles.sheet, { height: sheetHeight, backgroundColor: colors.background }]}>
          <Ground mood={mood} />
          <SheetBar title={title} onCancel={onCancel} confirm={confirm} />
          {scroll ? (
            <ScrollView
              contentContainerStyle={[styles.content, { paddingBottom: insets.bottom + 32 }]}
              keyboardShouldPersistTaps="handled"
              showsVerticalScrollIndicator={false}
            >
              {children}
            </ScrollView>
          ) : (
            <View style={[styles.content, { flex: 1, paddingBottom: insets.bottom + 16 }]}>{children}</View>
          )}
        </View>
      </KeyboardAvoidingView>
    </Modal>
  );
}

/** The sheet's top bar: a round glass X, the title, and the confirming action. */
export function SheetBar({
  title,
  onCancel,
  confirm,
  back,
  trailing,
}: {
  title: string;
  onCancel: () => void;
  confirm?: { title: string; onPress: () => void; disabled?: boolean };
  /** A page inside the sheet: a back chevron in place of the X. */
  back?: boolean;
  /** Something else on the right, in place of the confirming action. */
  trailing?: ReactNode;
}) {
  const { colors } = useTheme();
  return (
    <View style={styles.bar}>
      <KeyPress onPress={onCancel} radius={22} accessibilityRole="button" accessibilityLabel={back ? 'Back' : 'Cancel'}>
        <Glass radius={22} style={styles.round}>
          <Ionicons name={back ? 'chevron-back' : 'close'} size={22} color={colors.ink} />
        </Glass>
      </KeyPress>
      <T variant="headline" style={styles.title} numberOfLines={1}>
        {title}
      </T>
      {trailing ? (
        <View style={styles.round}>{trailing}</View>
      ) : confirm ? (
        <KeyPress onPress={confirm.onPress} disabled={confirm.disabled} radius={22} accessibilityRole="button" accessibilityLabel={confirm.title}>
          <View style={[styles.confirm, { backgroundColor: colors.cool }]}>
            <T variant="headline" color="#FFFFFF">
              {confirm.title}
            </T>
          </View>
        </KeyPress>
      ) : (
        <View style={styles.round} />
      )}
    </View>
  );
}

/**
 * A route shown as a sheet: slides up over the screen it came from, with
 * the same bar as `Sheet`. Its stack entry sets presentation 'modal'.
 */
export function SheetScreen({
  title,
  onCancel,
  confirm,
  back,
  backLabel = 'Back',
  trailing,
  children,
  mood = moods.neutral,
}: {
  title: string;
  onCancel: () => void;
  confirm?: { title: string; onPress: () => void; disabled?: boolean };
  back?: boolean;
  /** The desktop breadcrumb's word for the page `back` returns to. */
  backLabel?: string;
  trailing?: ReactNode;
  children: ReactNode;
  mood?: Mood;
}) {
  const insets = useSafeAreaInsets();
  // The web's desktop layout: the sheet's content as a page in the content
  // column, Cancel and the confirming action beside its title (always false on native).
  const desktop = useDesktop();
  if (desktop) {
    return (
      <DesktopPage
        title={title}
        crumb={back ? { label: backLabel, onPress: onCancel } : undefined}
        mood={mood}
        width={readingWidth}
        trailing={
          <View style={styles.paneActions}>
            {trailing}
            {back ? null : <Act title="Cancel" onPress={onCancel} />}
            {confirm ? <Act title={confirm.title} onPress={confirm.onPress} disabled={confirm.disabled} primary /> : null}
          </View>
        }
      >
        {children}
      </DesktopPage>
    );
  }
  return (
    <KeyboardAvoidingView behavior="padding" style={{ flex: 1 }}>
      <Ground mood={mood} />
      <View style={{ paddingTop: insets.top }}>
        <SheetBar title={title} onCancel={onCancel} confirm={confirm} back={back} trailing={trailing} />
      </View>
      <ScrollView
        contentContainerStyle={[styles.content, { paddingBottom: insets.bottom + 32, width: '100%', maxWidth: 560, alignSelf: 'center' }]}
        keyboardShouldPersistTaps="handled"
        showsVerticalScrollIndicator={false}
      >
        {children}
      </ScrollView>
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1, justifyContent: 'flex-end' },
  scrim: { ...StyleSheet.absoluteFill, backgroundColor: 'rgba(0,0,0,0.25)' },
  sheet: { borderTopLeftRadius: 34, borderTopRightRadius: 34, overflow: 'hidden' },
  bar: { flexDirection: 'row', alignItems: 'center', paddingHorizontal: 16, paddingTop: 14, paddingBottom: 6, gap: 12 },
  round: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  title: { flex: 1, textAlign: 'center' },
  confirm: { height: 44, minWidth: 44, borderRadius: 22, paddingHorizontal: 18, alignItems: 'center', justifyContent: 'center' },
  content: { paddingHorizontal: 16, paddingTop: 8 },
  center: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: 40 },
  dialog: { width: '100%', maxWidth: 520, borderRadius: 12, borderWidth: StyleSheet.hairlineWidth, overflow: 'hidden', boxShadow: '0px 24px 60px rgba(0, 0, 0, 0.25)' },
  paneActions: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  deskBar: { flexDirection: 'row', alignItems: 'center', gap: 8, paddingHorizontal: 20, height: 56, borderBottomWidth: StyleSheet.hairlineWidth },
  deskContent: { paddingHorizontal: 20, paddingTop: 16 },
});
