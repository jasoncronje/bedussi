/**
 * A confirmation, like SwiftUI's confirmationDialog and alert: a question
 * on glass, its actions under it.
 */

import { Modal, Pressable, StyleSheet, View } from 'react-native';

import { Act, dtext } from '@/desktop/ui';
import { useDesktopScale } from '@/desktop/useDesktop';
import { useTheme } from '@/design';

import { Glass } from './Glass';
import { Hairline } from './Row';
import { T } from './Text';

export interface DialogAction {
  title: string;
  onPress: () => void;
  destructive?: boolean;
  cancel?: boolean;
}

export function Dialog({
  visible,
  title,
  message,
  actions,
  onDismiss,
}: {
  visible: boolean;
  title: string;
  message?: string | null;
  actions: DialogAction[];
  onDismiss: () => void;
}) {
  const { colors, scheme } = useTheme();
  const desk = useDesktopScale();
  if (desk) {
    // The desktop layout: a small flat card, the question on the left and its actions in a row under it.
    const ordered = [...actions.filter((a) => a.cancel), ...actions.filter((a) => !a.cancel)];
    return (
      <Modal visible={visible} transparent animationType="fade" onRequestClose={onDismiss}>
        <Pressable style={[StyleSheet.absoluteFill, { backgroundColor: 'rgba(0,0,0,0.25)' }]} onPress={onDismiss} accessibilityLabel="Close" />
        <View style={styles.center} pointerEvents="box-none">
          <View style={[styles.deskCard, { backgroundColor: colors.background, borderColor: colors.line }]} accessibilityRole="alert">
            <T style={dtext(15, 'semibold', 20)}>{title}</T>
            {message ? (
              <T style={dtext(13, 'regular', 18)} tone="dim">
                {message}
              </T>
            ) : null}
            <View style={styles.deskActions}>
              {ordered.map((action) => (
                <Act
                  key={action.title}
                  title={action.title}
                  tone={action.destructive ? 'red' : undefined}
                  onPress={() => {
                    onDismiss();
                    action.onPress();
                  }}
                />
              ))}
            </View>
          </View>
        </View>
      </Modal>
    );
  }
  return (
    <Modal visible={visible} transparent animationType="fade" onRequestClose={onDismiss} statusBarTranslucent navigationBarTranslucent>
      <Pressable style={[StyleSheet.absoluteFill, { backgroundColor: 'rgba(0,0,0,0.3)' }]} onPress={onDismiss} />
      <View style={styles.center} pointerEvents="box-none">
        <Glass radius={26} style={[styles.card, { backgroundColor: scheme === 'dark' ? 'rgba(44,44,48,0.96)' : 'rgba(250,250,252,0.97)' }]}>
          <View style={styles.text}>
            <T variant="headline" style={{ textAlign: 'center' }}>
              {title}
            </T>
            {message ? (
              <T variant="subheadline" tone="dim" style={{ textAlign: 'center' }}>
                {message}
              </T>
            ) : null}
          </View>
          {actions.map((action) => (
            <View key={action.title}>
              <Hairline />
              <Pressable
                onPress={() => {
                  onDismiss();
                  action.onPress();
                }}
                style={({ pressed }) => [styles.action, pressed && { backgroundColor: colors.key }]}
                accessibilityRole="button"
              >
                <T weight={action.cancel ? 'semibold' : 'regular'} color={action.destructive ? colors.warm : colors.ink}>
                  {action.title}
                </T>
              </Pressable>
            </View>
          ))}
        </Glass>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  center: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: 40 },
  card: { width: '100%', maxWidth: 320, overflow: 'hidden' },
  text: { padding: 20, gap: 6 },
  action: { minHeight: 48, alignItems: 'center', justifyContent: 'center' },
  deskCard: { width: '100%', maxWidth: 400, borderRadius: 12, borderWidth: StyleSheet.hairlineWidth, padding: 20, gap: 6, boxShadow: '0px 24px 60px rgba(0, 0, 0, 0.25)' },
  deskActions: { flexDirection: 'row', justifyContent: 'flex-end', gap: 8, marginTop: 14 },
});
