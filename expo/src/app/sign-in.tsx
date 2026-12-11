/**
 * Web only: the door to the Bedussi container. Sign in with its password, or
 * learn that web control is off until the container has one. Same sky, mark
 * and column as onboarding, which the web build never shows.
 */

import { useRef, useState, type ComponentRef } from 'react';
import { Platform, ScrollView, StyleSheet, TextInput, View, useWindowDimensions, type TextStyle } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { Panel } from '@/components/Glass';
import { PairButton } from '@/components/onboarding/PairButton';
import { Wordmark } from '@/components/onboarding/Wordmark';
import { Row } from '@/components/Row';
import { Ground } from '@/components/Sky';
import { T } from '@/components/Text';
import { moods, text, useTheme } from '@/design';
import { useHub } from '@/hub/context';

// The browser's own focus ring reads as a stock form; the caret shows focus in
// this one-field row. React Native's types know only solid/dotted/dashed.
const noFocusRing = Platform.OS === 'web' ? ({ outlineStyle: 'none' } as unknown as TextStyle) : null;

export default function SignIn() {
  const insets = useSafeAreaInsets();
  const { height } = useWindowDimensions();
  const { connection } = useHub();

  return (
    <View style={styles.fill}>
      <Ground mood={moods.cool} />
      <ScrollView contentContainerStyle={{ minHeight: height, paddingTop: insets.top, paddingBottom: insets.bottom + 24 }} bounces={false} keyboardShouldPersistTaps="handled">
        <View style={styles.column}>
          <View style={{ paddingTop: 84 }} accessibilityRole="header" accessibilityLabel="Bedussi">
            <Wordmark width={208} />
          </View>
          <T variant="title3" tone="dim" style={{ paddingTop: 16 }}>
            Sleep on your own network.
          </T>
          <View style={{ flex: 1, minHeight: 48 }} />
          {connection === 'webOff' ? <WebOff /> : <PasswordForm />}
        </View>
      </ScrollView>
    </View>
  );
}

function PasswordForm() {
  const { colors } = useTheme();
  const { signIn, sessionEnded } = useHub();
  const [password, setPassword] = useState('');
  const [isSigningIn, setSigningIn] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const field = useRef<ComponentRef<typeof TextInput>>(null);

  const submit = async () => {
    if (password === '' || isSigningIn) return;
    setProblem(null);
    setSigningIn(true);
    try {
      await signIn(password);
    } catch (e) {
      setProblem(e instanceof Error ? e.message : String(e));
      setPassword('');
      field.current?.focus();
    } finally {
      setSigningIn(false);
    }
  };

  return (
    <View>
      <Panel>
        <Row
          title="Password"
          showsLine={false}
          trailing={
            <TextInput
              ref={field}
              value={password}
              onChangeText={setPassword}
              onSubmitEditing={() => void submit()}
              secureTextEntry
              autoFocus
              autoCapitalize="none"
              autoCorrect={false}
              autoComplete="current-password"
              textContentType="password"
              returnKeyType="go"
              editable={!isSigningIn}
              placeholder="Required"
              placeholderTextColor={colors.faint}
              style={[text('body'), styles.field, noFocusRing, { color: colors.ink }]}
              accessibilityLabel="Password"
            />
          }
        />
      </Panel>
      <T variant="subheadline" tone={problem ? 'warm' : 'dim'} style={styles.note} accessibilityLiveRegion="polite">
        {problem ?? (sessionEnded ? 'Your session ended. Sign in again.' : 'The password set on this Bedussi server.')}
      </T>
      <View style={{ paddingTop: 20 }}>
        <PairButton
          title={isSigningIn ? 'Signing in' : 'Sign in'}
          busy={isSigningIn}
          disabled={password === '' || isSigningIn}
          onPress={() => void submit()}
        />
      </View>
    </View>
  );
}

function WebOff() {
  return (
    <View style={{ gap: 20 }}>
      <Panel>
        <View style={styles.off}>
          <T variant="title3" weight="semibold">
            Web control is off
          </T>
          <T tone="dim">
            This server has no web password yet, so it keeps the bed closed to browsers. Set BEDUSSI_WEB_PASSWORD on the Bedussi container, restart it, then come back here.
          </T>
        </View>
      </Panel>
      <PairButton
        title="Check again"
        symbol="arrow.clockwise"
        onPress={() => {
          if (Platform.OS === 'web') window.location.reload();
        }}
      />
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  column: { flex: 1, width: '100%', maxWidth: 560, alignSelf: 'center', paddingHorizontal: 16 },
  field: { flex: 1, textAlign: 'right', paddingVertical: 8, minWidth: 160 },
  note: { paddingTop: 12, paddingHorizontal: 20, minHeight: 36 },
  off: { gap: 8, paddingVertical: 12 },
});
