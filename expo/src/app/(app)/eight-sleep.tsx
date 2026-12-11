/**
 * Copies the nights Eight Sleep has kept to the hub (EightSleepImportSheet.swift).
 * Signs in, lists the sleepers Eight Sleep has on that bed, and copies each
 * one into the Bedussi profile picked for them, whichever side they slept
 * on. The password is not kept, and the hub never talks to Eight Sleep
 * (docs/IMPORT.md). Android only: browsers refuse Eight Sleep's API.
 */

import type { ImportSummary, Profile } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { useEffect, useRef, useState, type ComponentRef } from 'react';
import { ActivityIndicator, BackHandler, Pressable, StyleSheet, TextInput, View } from 'react-native';

import { Dropdown } from '@/components/Controls';
import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { errorText } from '@/components/hub/format';
import { runImport, signIn as signInToEightSleep, sleepers as sleepersOf, type Account, type Mapping, type Progress, type Sleeper } from '@/components/import/eightSleep';
import { KeyPress } from '@/components/Press';
import { Hairline, Row, SectionLabel } from '@/components/Row';
import { useSettings } from '@/components/settings';
import { SheetScreen } from '@/components/Sheet';
import { Caps, T } from '@/components/Text';
import { useHub } from '@/hub/context';
import { numeral, text, useTheme } from '@/design';

const skip = '';

const monthYear = (day: string | null) => {
  if (!day) return null;
  const [y, m] = day.split('-').map(Number);
  if (!y || !m) return null;
  return new Date(y, m - 1, 1).toLocaleDateString(undefined, { month: 'short', year: 'numeric' });
};

const sleeperTitle = (s: Sleeper) => {
  const name = s.name ?? (s.isYou ? 'You' : 'Other sleeper');
  return s.isYou && s.name ? `${name} (you)` : name;
};

/** You go to this phone's profile; anyone else to the profile on their side, if it isn't taken. Everyone else is skipped. */
function defaultMapping(sleepers: Sleeper[], profiles: Profile[], phoneProfileID: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const sleeper of sleepers) {
    const taken = new Set(Object.values(out));
    const own = sleeper.isYou ? profiles.find((p) => p.id === phoneProfileID) : undefined;
    const onSide = profiles.find((p) => sleeper.side !== null && p.zone === sleeper.side && !taken.has(p.id));
    const pick = own ?? onSide ?? (sleeper.isYou ? profiles[0] : undefined);
    if (pick && !taken.has(pick.id)) out[sleeper.id] = pick.id;
  }
  return out;
}

export default function EightSleepImport() {
  const { client, state } = useHub();
  const { colors } = useTheme();
  const { profileID: phoneProfileID } = useSettings();
  const profiles = state?.profiles ?? [];
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [account, setAccount] = useState<Account | null>(null);
  const [sleepers, setSleepers] = useState<Sleeper[]>([]);
  /** Sleeper id to profile id; missing or empty means skip. */
  const [mapping, setMapping] = useState<Record<string, string>>({});
  const [summary, setSummary] = useState<Record<string, ImportSummary> | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [isRunning, setRunning] = useState(false);
  const [isConfirmingRemove, setConfirmingRemove] = useState(false);
  const running = useRef<AbortController | null>(null);
  const passwordField = useRef<ComponentRef<typeof TextInput>>(null);

  const loadSummary = async () => {
    if (!client) return;
    try {
      setSummary((await client.eightSleepImports()).profiles);
    } catch {}
  };
  useEffect(() => {
    let live = true;
    client
      ?.eightSleepImports()
      .then((r) => live && setSummary(r.profiles))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [client]);
  useEffect(() => () => running.current?.abort(), []);

  const close = () => (router.canGoBack() ? router.back() : router.replace('/settings'));
  const stopOrClose = () => (isRunning ? running.current?.abort() : close());

  // Android back stops a running import rather than leaving it.
  useEffect(() => {
    if (!isRunning) return;
    const sub = BackHandler.addEventListener('hardwareBackPress', () => {
      running.current?.abort();
      return true;
    });
    return () => sub.remove();
  }, [isRunning]);

  const mappings: Mapping[] = sleepers.flatMap((sleeper) => (mapping[sleeper.id] ? [{ sleeper, profileID: mapping[sleeper.id]! }] : []));
  const canSignIn = email.includes('@') && password !== '' && !isRunning;
  const canImport = mappings.length > 0 && !isRunning && client !== null;

  const summaryOf = (p: Profile): ImportSummary => summary?.[p.id.toLowerCase()] ?? { nights: 0, first: null, last: null };
  const held = profiles.filter((p) => summaryOf(p).nights > 0);

  const signIn = async () => {
    if (!canSignIn) return;
    setProblem(null);
    const controller = new AbortController();
    running.current = controller;
    setRunning(true);
    try {
      const signedIn = await signInToEightSleep(email, password, controller.signal);
      const found = await sleepersOf(signedIn, controller.signal);
      setPassword('');
      setSleepers(found);
      setMapping(defaultMapping(found, profiles, phoneProfileID));
      setAccount(signedIn);
    } catch (e) {
      if (!controller.signal.aborted) setProblem(errorText(e));
    } finally {
      running.current = null;
      setRunning(false);
    }
  };

  const start = async () => {
    if (!canImport || !account || !client) return;
    setProblem(null);
    setProgress(null);
    const controller = new AbortController();
    running.current = controller;
    setRunning(true);
    let last: Progress | null = null;
    try {
      await runImport(
        mappings,
        account,
        client,
        (p) => {
          last = p;
          setProgress(p);
        },
        controller.signal,
      );
    } catch (e) {
      const saved = (last as Progress | null)?.nightsSaved;
      if (controller.signal.aborted) setProblem(saved !== undefined ? `Stopped after ${saved} nights. Import again to carry on.` : 'Stopped.');
      else setProblem(errorText(e));
    } finally {
      running.current = null;
      setRunning(false);
      await loadSummary();
    }
  };

  const remove = async (profile: Profile) => {
    if (!client) return;
    try {
      await client.deleteEightSleepNights(profile.id);
      await loadSummary();
    } catch (e) {
      setProblem(errorText(e));
    }
  };

  const progressText = (p: Progress) => {
    const nights = `${p.nightsSaved} ${p.nightsSaved === 1 ? 'night' : 'nights'}`;
    const lead = mappings.length > 1 && p.sleeper ? `Reading ${p.sleeper}’s nights…` : 'Reading Eight Sleep…';
    const oldest = monthYear(p.oldestDay);
    return oldest ? `${lead} ${nights}, back to ${oldest}` : `${lead} ${nights}`;
  };

  const note = (message: string, warm = false) => (
    <T variant="subheadline" tone={warm ? 'warm' : 'dim'} style={styles.note}>
      {message}
    </T>
  );

  const finished = progress?.isFinished && problem === null;

  return (
    <SheetScreen title="Eight Sleep history" onCancel={stopOrClose}>
      {held.length > 0 ? (
        <Panel style={{ marginBottom: 24 }}>
          {held.map((p, i) => {
            const s = summaryOf(p);
            const first = monthYear(s.first);
            const last = monthYear(s.last);
            return <Row key={p.id} title={p.name} subtitle={first && last ? `${first} to ${last}` : null} showsLine={i > 0} trailing={<T tone="dim">{`${s.nights} nights`}</T>} />;
          })}
          <Hairline />
          <Pressable onPress={() => setConfirmingRemove(true)} disabled={isRunning} accessibilityRole="button">
            <T color={colors.red} style={styles.destructive}>
              Remove imported nights
            </T>
          </Pressable>
        </Panel>
      ) : null}

      {finished && progress ? (
        <>
          <View style={styles.finished}>
            <Caps>Imported</Caps>
            <T style={numeral(64, 'semibold')}>{String(progress.nightsSaved)}</T>
            <T variant="subheadline" tone="dim">
              {progress.nightsSaved === 1 ? 'night' : 'nights'}
            </T>
          </View>
          <BigKey label="Done" enabled onPress={close} />
        </>
      ) : account === null ? (
        <>
          <Panel style={{ opacity: isRunning ? 0.6 : 1 }}>
            <Row
              title="Email"
              showsLine={false}
              trailing={
                <TextInput
                  value={email}
                  onChangeText={setEmail}
                  editable={!isRunning}
                  placeholder="you@example.com"
                  placeholderTextColor={colors.faint}
                  keyboardType="email-address"
                  autoCapitalize="none"
                  autoCorrect={false}
                  autoComplete="email"
                  textContentType="username"
                  returnKeyType="next"
                  onSubmitEditing={() => passwordField.current?.focus()}
                  style={[text('body'), styles.input, { color: colors.ink }]}
                  accessibilityLabel="Email"
                />
              }
            />
            <Row
              title="Password"
              trailing={
                <TextInput
                  ref={passwordField}
                  value={password}
                  onChangeText={setPassword}
                  editable={!isRunning}
                  placeholder="Eight Sleep"
                  placeholderTextColor={colors.faint}
                  secureTextEntry
                  autoComplete="password"
                  textContentType="password"
                  returnKeyType="go"
                  onSubmitEditing={() => void signIn()}
                  style={[text('body'), styles.input, { color: colors.ink }]}
                  accessibilityLabel="Password"
                />
              }
            />
          </Panel>
          {problem ? note(problem, true) : note("Sign in to see who sleeps on your Eight Sleep. Your password isn't saved.")}
          <BigKey label={isRunning ? 'Signing in' : 'Sign in'} enabled={canSignIn} isRunning={isRunning} onPress={() => void signIn()} />
        </>
      ) : (
        <>
          <SectionLabel>Copy each sleeper to</SectionLabel>
          <Panel>
            <View pointerEvents={isRunning ? 'none' : 'auto'}>
              {sleepers.map((sleeper, i) => (
                <Dropdown
                  key={sleeper.id}
                  title={sleeperTitle(sleeper)}
                  subtitle={sleeper.side ? `${sleeper.side === 'left' ? 'Left' : 'Right'} side in Eight Sleep` : undefined}
                  showsLine={i > 0}
                  selection={mapping[sleeper.id] ?? skip}
                  options={[...profiles.map((p) => ({ value: p.id, name: p.name })), { value: skip, name: 'Skip' }]}
                  onSelect={(id) => setMapping((m) => ({ ...m, [sleeper.id]: id }))}
                />
              ))}
            </View>
          </Panel>
          {problem
            ? note(problem, true)
            : progress
              ? note(progressText(progress))
              : sleepers.length === 1
                ? note('Eight Sleep has nobody else on this bed. Each night goes to the profile you pick, whichever side it was on.')
                : note('Each night goes to the profile you pick, whichever side it was on.')}
          <BigKey label={isRunning ? 'Importing' : 'Import'} enabled={canImport} isRunning={isRunning} onPress={() => void start()} />
        </>
      )}

      <Dialog
        visible={isConfirmingRemove}
        title="Remove imported nights?"
        message="Only the copy on the hub. Eight Sleep keeps its own."
        onDismiss={() => setConfirmingRemove(false)}
        actions={[
          ...held.map((p) => ({ title: p.name, destructive: true, onPress: () => void remove(p) })),
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
    </SheetScreen>
  );
}

/** The wide ink key at the bottom of the sheet. */
function BigKey({ label, enabled, isRunning = false, onPress }: { label: string; enabled: boolean; isRunning?: boolean; onPress: () => void }) {
  const { colors } = useTheme();
  return (
    <KeyPress onPress={onPress} disabled={!enabled} radius={12} accessibilityRole="button" accessibilityLabel={label}>
      <View style={[styles.key, { backgroundColor: colors.ink, opacity: enabled || isRunning ? 1 : 0.4 }]}>
        {isRunning ? <ActivityIndicator color={colors.background} /> : null}
        <T variant="headline" color={colors.background}>
          {label}
        </T>
      </View>
    </KeyPress>
  );
}

const styles = StyleSheet.create({
  input: { flex: 1, textAlign: 'right', paddingVertical: 8, marginLeft: 16 },
  note: { paddingTop: 12, paddingHorizontal: 20 },
  key: { marginTop: 24, minHeight: 56, borderRadius: 12, flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 10 },
  destructive: { minHeight: 56, lineHeight: 56 },
  finished: { alignItems: 'center', gap: 8, paddingTop: 24 },
});
