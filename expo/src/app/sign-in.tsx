/**
 * Web only: the door to the Bedussi container. Sign in with its password, or
 * learn that web control is off until the container has one. Same sky, mark
 * and glass as onboarding, which the web build never shows.
 *
 * Two layouts. A phone-width window keeps the phone's: the mark at the top,
 * the form at the bottom where the thumb and the keyboard are. Anything wider
 * (a desktop browser, a tablet) gets one composed block, the mark and a
 * compact form together in the middle of the window, at the desktop's sizes.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import { useRef, useState, type ComponentRef, type ReactNode } from 'react';
import { ActivityIndicator, Platform, ScrollView, StyleSheet, TextInput, View, useWindowDimensions, type TextStyle } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { Panel } from '@/components/Glass';
import { Wordmark } from '@/components/onboarding/Wordmark';
import { KeyPress } from '@/components/Press';
import { Row } from '@/components/Row';
import { Ground } from '@/components/Sky';
import { T } from '@/components/Text';
import { DesktopScale } from '@/desktop/useDesktop';
import { moods, text, useTheme } from '@/design';
import { useHub } from '@/hub/context';

const isWeb = Platform.OS === 'web';

// The browser's own focus ring reads as a stock form; the caret shows focus in
// this one-field row. React Native's types know only solid/dotted/dashed.
const noFocusRing = isWeb ? ({ outlineStyle: 'none' } as unknown as TextStyle) : null;

/** Wider than a phone held upright: the centred layout. */
const wideMinWidth = 640;

export default function SignIn() {
  const insets = useSafeAreaInsets();
  const { width, height } = useWindowDimensions();
  const { connection } = useHub();
  const wide = isWeb && width >= wideMinWidth;
  const body = connection === 'webOff' ? <WebOff wide={wide} /> : <PasswordForm wide={wide} />;

  return (
    <View style={styles.fill}>
      <Ground mood={moods.cool} />
      <ScrollView
        contentContainerStyle={{ minHeight: height, paddingTop: insets.top, paddingBottom: insets.bottom + 24 }}
        bounces={false}
        keyboardShouldPersistTaps="handled"
      >
        {wide ? (
          // Desktop: the mark and the form as one block in the middle.
          <DesktopScale.Provider value>
            <View style={styles.centre}>
              <View style={styles.card}>
                <View style={styles.brandWide} accessibilityRole="header" accessibilityLabel="Bedussi">
                  <Wordmark width={164} />
                  <T variant="title3" tone="dim" style={{ paddingTop: 10 }}>
                    Sleep on your own network.
                  </T>
                </View>
                {body}
              </View>
            </View>
          </DesktopScale.Provider>
        ) : (
          // Phone: the mark at the top, the form down by the thumb.
          <View style={styles.column}>
            <View style={{ paddingTop: 84 }} accessibilityRole="header" accessibilityLabel="Bedussi">
              <Wordmark width={208} />
            </View>
            <T variant="title3" tone="dim" style={{ paddingTop: 16 }}>
              Sleep on your own network.
            </T>
            <View style={{ flex: 1, minHeight: 48 }} />
            {body}
          </View>
        )}
      </ScrollView>
    </View>
  );
}

/**
 * On the web, a real <form>: password managers look for one to fill and to
 * offer saving, and Enter in it submits. A hidden username field gives the
 * manager something to file the password under (the container has one
 * password, no accounts), named after this server's address.
 */
function WebForm({ onSubmit, children }: { onSubmit: () => void; children: ReactNode }) {
  if (!isWeb) return <>{children}</>;
  return (
    <form
      method="post"
      action="/auth/login"
      noValidate
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit();
      }}
      style={{ display: 'flex', flexDirection: 'column' }}
    >
      <input
        type="text"
        name="username"
        autoComplete="username"
        value={typeof window === 'undefined' ? 'bedussi' : window.location.hostname}
        readOnly
        tabIndex={-1}
        aria-hidden
        style={visuallyHidden}
      />
      {children}
    </form>
  );
}

const visuallyHidden = { position: 'absolute', width: 1, height: 1, padding: 0, margin: -1, overflow: 'hidden', clip: 'rect(0 0 0 0)', border: 0 } as const;

function PasswordForm({ wide }: { wide: boolean }) {
  const { colors } = useTheme();
  const { signIn, sessionEnded } = useHub();
  const [password, setPassword] = useState('');
  const [isSigningIn, setSigningIn] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const field = useRef<ComponentRef<typeof TextInput>>(null);
  // Enter fires both the field's submit and the form's; the state is a render late.
  const inFlight = useRef(false);

  const submit = async () => {
    if (inFlight.current) return;
    if (password === '') {
      field.current?.focus();
      return;
    }
    inFlight.current = true;
    setProblem(null);
    setSigningIn(true);
    try {
      await signIn(password);
    } catch (e) {
      setProblem(e instanceof Error ? e.message : String(e));
      setPassword('');
      setTimeout(() => field.current?.focus(), 0);
    } finally {
      inFlight.current = false;
      setSigningIn(false);
    }
  };

  const note: Note = problem
    ? { words: problem, icon: 'alert-circle', tone: 'warm' }
    : sessionEnded
      ? { words: 'Your session ended. Sign in again.', icon: 'time-outline', tone: 'ink' }
      : { words: 'The password set on this Bedussi server.', tone: 'dim' };

  return (
    <WebForm onSubmit={() => void submit()}>
      <Panel tint={problem ? warmWash(colors.warm) : undefined}>
        <Row
          title="Password"
          showsLine={false}
          trailing={
            <TextInput
              ref={field}
              value={password}
              onChangeText={(v) => {
                setPassword(v);
                if (problem) setProblem(null);
              }}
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
              style={[text('body', undefined, wide), styles.field, noFocusRing, { color: colors.ink }]}
              accessibilityLabel="Password"
              {...(isWeb ? ({ id: 'password' } as object) : {})}
            />
          }
        />
      </Panel>
      <NoteLine note={note} wide={wide} />
      <View style={{ paddingTop: wide ? 8 : 20 }}>
        <SignInButton wide={wide} busy={isSigningIn} ready={password !== ''} onPress={() => void submit()} />
      </View>
    </WebForm>
  );
}

/** A faint wash of the warning colour over the glass, while the password was wrong. */
const warmWash = (warm: string) => `${warm}14`;

type Note = { words: string; icon?: 'alert-circle' | 'time-outline'; tone: 'warm' | 'ink' | 'dim' };

/** The line under the field: what to type, that the session ended, or what went wrong. */
function NoteLine({ note, wide }: { note: Note; wide: boolean }) {
  const { colors } = useTheme();
  return (
    <View style={styles.note} accessibilityLiveRegion="polite" accessibilityRole={note.tone === 'warm' ? 'alert' : undefined}>
      {note.icon ? <Ionicons name={note.icon} size={wide ? 14 : 17} color={note.tone === 'warm' ? colors.warm : colors.dim} style={{ marginTop: wide ? 1 : 2 }} /> : null}
      <T variant="subheadline" tone={note.tone} style={{ flex: 1 }}>
        {note.words}
      </T>
    </View>
  );
}

/**
 * The ink key. Before there's a password it waits as a quiet glass key with
 * the words still legible, rather than a washed-out black one that reads as
 * broken; while signing in it stays ink, with the spinner.
 */
function SignInButton({ wide, busy, ready, onPress }: { wide: boolean; busy: boolean; ready: boolean; onPress: () => void }) {
  const { colors } = useTheme();
  const live = ready || busy;
  return (
    <KeyPress
      onPress={onPress}
      // Never `disabled`: KeyPress fades a disabled key, which would grey the
      // spinner out too. submit() ignores presses while one is in flight.
      radius={12}
      accessibilityRole="button"
      accessibilityLabel={busy ? 'Signing in' : 'Sign in'}
      accessibilityState={{ disabled: !ready || busy, busy }}
    >
      <View style={[styles.button, { minHeight: wide ? 44 : 56, backgroundColor: live ? colors.ink : colors.key }]}>
        {busy ? <ActivityIndicator size="small" color={colors.background} /> : null}
        <T variant="headline" tone={live ? 'background' : 'dim'}>
          {busy ? 'Signing in…' : 'Sign in'}
        </T>
      </View>
    </KeyPress>
  );
}

function WebOff({ wide }: { wide: boolean }) {
  const { colors } = useTheme();
  return (
    <View style={{ gap: wide ? 16 : 20 }}>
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
      <KeyPress
        onPress={() => {
          if (isWeb) window.location.reload();
        }}
        radius={12}
        accessibilityRole="button"
        accessibilityLabel="Check again"
      >
        <View style={[styles.button, { minHeight: wide ? 44 : 56, backgroundColor: colors.ink }]}>
          <Ionicons name="refresh" size={wide ? 16 : 20} color={colors.background} />
          <T variant="headline" tone="background">
            Check again
          </T>
        </View>
      </KeyPress>
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  column: { flex: 1, width: '100%', maxWidth: 560, alignSelf: 'center', paddingHorizontal: 16 },
  // A little above the optical middle, where a centred block looks centred.
  centre: { flex: 1, alignItems: 'center', justifyContent: 'center', paddingHorizontal: 24, paddingTop: 48, paddingBottom: 96 },
  card: { width: '100%', maxWidth: 380 },
  brandWide: { alignItems: 'center', paddingBottom: 36 },
  field: { flex: 1, textAlign: 'right', paddingVertical: 8, minWidth: 160 },
  note: { flexDirection: 'row', gap: 6, paddingTop: 10, paddingHorizontal: 20, minHeight: 40 },
  off: { gap: 8, paddingVertical: 12 },
  button: { borderRadius: 12, flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 10 },
});
