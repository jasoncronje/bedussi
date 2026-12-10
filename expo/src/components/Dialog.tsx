/**
 * A confirmation, like SwiftUI's confirmationDialog and alert: a question
 * on glass, its actions under it.
 */

import { Modal, Pressable, StyleSheet, View } from 'react-native';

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
});
