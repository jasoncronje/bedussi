/**
 * How the bed's presence becomes nights and naps: the rules, which sides
 * are tracked, and the rebuild (docs/SESSIONS.md). Shown only on a hub that
 * has these routes.
 */

import type { BedModeSetting, SessionSettingsChange } from '@bedussi/hub-client';
import { Redirect, useIsFocused } from 'expo-router';
import { useEffect, useState } from 'react';
import { ActivityIndicator, StyleSheet } from 'react-native';

import { Dropdown } from '@/components/Controls';
import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { dayMonthTime } from '@/components/hub/format';
import { Action, LinkRow, Row, SectionLabel } from '@/components/Row';
import { Screen } from '@/components/Screen';
import {
  bedModeNames,
  bedModeSettingName,
  bedModeSettings,
  hasSessionEdits,
  longExitChoices,
  minuteOptions,
  nightChoices,
  onChangeNames,
  rebuildReason,
  rebuildResult,
  rulesProblem,
  shortestChoices,
  spanText,
} from '@/components/sleep/sessionEdits';
import { SessionsError } from '@/components/sleep/SessionsError';
import { useSessions } from '@/components/sleep/useSessions';
import { T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { useDesktopScale } from '@/desktop/useDesktop';
import { useTheme } from '@/design';

/** A change waiting for a yes: what it is, and what to tell the person first. */
interface Pending {
  change: SessionSettingsChange;
  title: string;
  message: string;
  confirm: string;
}

export default function SessionsScreen() {
  const { colors } = useTheme();
  const { state } = useBed();
  const store = useSessions();
  const desk = useDesktopScale();
  const isFocused = useIsFocused();
  const [pending, setPending] = useState<Pending | null>(null);
  const [isConfirmingRebuild, setConfirmingRebuild] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const { loadSettings } = store;
  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  if (!state) return null;
  if (!hasSessionEdits(state) || !store.hasRoutes) return <Redirect href="/settings" />;

  const view = store.settings;
  if (!view) {
    return (
      <Screen title="Sleep sessions">
        <ActivityIndicator color={colors.dim} style={{ marginTop: 120 }} />
        <SessionsError visible={isFocused} store={store} />
      </Screen>
    );
  }

  const rules = view.settings;
  const days = view.rebuild.retentionDays;
  const rebuilds = rules.onChange === 'rebuild';
  const open = state.presence.sessions;
  const someoneInBed = !!(open.left || open.right || open.bed);

  /** A rule: sent at once when past sessions stay, asked about first when the change rebuilds them. */
  const setRule = (change: SessionSettingsChange, what: string) => {
    const bad = rulesProblem({ ...rules, ...change });
    if (bad) return setProblem(bad);
    if (!rebuilds) return void store.change(change);
    setPending({
      change,
      title: `${what}?`,
      message: `The hub then works out the last ${days} days of nights and naps again with it. Sessions you changed or deleted by hand stay as they are.`,
      confirm: 'Change and rebuild',
    });
  };

  const setBedMode = (mode: BedModeSetting) => {
    if (mode === view.bedMode) return;
    const change = { bedMode: mode };
    if (!someoneInBed) return void store.change(change);
    setPending({
      change,
      title: 'Change who sleeps here?',
      message: 'Someone is in bed. The session that is open now is dropped, and a new one starts under the new setting.',
      confirm: 'Change',
    });
  };

  const last = view.rebuild.last;
  const rebuildLine = view.rebuild.running
    ? 'Working through what the bed recorded…'
    : last
      ? `${dayMonthTime(new Date(last.atMs))}, ${rebuildReason(last.reason)}. ${rebuildResult(last)}`
      : 'Not run since the hub started';

  return (
    <Screen title="Sleep sessions">
      <Panel>
        <LinkRow title="Nights and naps" subtitle="Fix or delete what the bed got wrong" showsLine={false} href="/sessions/all" />
      </Panel>

      <SectionLabel>Rules</SectionLabel>
      <Panel>
        <Dropdown
          title="Shortest session"
          subtitle="Anything shorter isn't kept"
          selection={rules.shortestMinutes}
          options={minuteOptions(shortestChoices, rules.shortestMinutes)}
          onSelect={(shortestMinutes) => shortestMinutes !== rules.shortestMinutes && setRule({ shortestMinutes }, `Keep sessions from ${spanText(shortestMinutes)}`)}
          showsLine={false}
        />
        <Dropdown
          title="A night is at least"
          subtitle="Anything shorter is a nap"
          selection={rules.nightMinutes}
          options={minuteOptions(nightChoices, rules.nightMinutes)}
          onSelect={(nightMinutes) => nightMinutes !== rules.nightMinutes && setRule({ nightMinutes }, `Count ${spanText(nightMinutes)} as a night`)}
        />
        <Dropdown
          title="Longest time out of bed"
          subtitle="In a night. Longer than this ends it"
          selection={rules.longExitMinutes}
          options={minuteOptions(longExitChoices, rules.longExitMinutes)}
          onSelect={(longExitMinutes) => longExitMinutes !== rules.longExitMinutes && setRule({ longExitMinutes }, `Allow ${spanText(longExitMinutes)} out of bed`)}
        />
        <Dropdown
          title="Past sessions"
          subtitle="When a rule changes"
          selection={rules.onChange}
          options={[
            { value: 'forwardOnly', name: onChangeNames.forwardOnly },
            { value: 'rebuild', name: onChangeNames.rebuild },
          ]}
          onSelect={(onChange) => onChange !== rules.onChange && void store.change({ onChange })}
        />
      </Panel>
      <T variant="footnote" tone="dim" style={[styles.note, desk && styles.deskNote]}>
        {rebuilds
          ? `Changing a rule works out the last ${days} days again. Sessions you changed or deleted by hand stay as they are.`
          : 'A new rule counts from the next night. Sessions already recorded stay as they are.'}
      </T>

      <SectionLabel>The bed</SectionLabel>
      <Panel>
        <Dropdown
          title="Who sleeps here"
          subtitle={view.bedMode === 'auto' ? `Now: ${bedModeNames[view.bedModeInUse].toLowerCase()}` : undefined}
          selection={view.bedMode}
          options={bedModeSettings.map((mode) => ({ value: mode, name: bedModeSettingName(mode) }))}
          onSelect={setBedMode}
          showsLine={false}
        />
      </Panel>
      <T variant="footnote" tone="dim" style={[styles.note, desk && styles.deskNote]}>
        Decides which side makes sessions, and nothing else. With one sleeper, rolling to the other side isn&apos;t getting up.
      </T>

      <SectionLabel>History</SectionLabel>
      <Panel>
        <Row
          title="Rebuild past sessions"
          subtitle={rebuildLine}
          showsLine={false}
          trailing={<Action title={view.rebuild.running ? 'Rebuilding' : 'Rebuild'} busy={view.rebuild.running} disabled={view.rebuild.running} onPress={() => setConfirmingRebuild(true)} />}
        />
      </Panel>
      <T variant="footnote" tone="dim" style={[styles.note, desk && styles.deskNote]}>
        Works out the last {days} days of nights and naps again from what the bed recorded, with today&apos;s rules. It changes nothing on the bed.
      </T>

      <Dialog
        visible={pending !== null}
        title={pending?.title ?? ''}
        message={pending?.message}
        onDismiss={() => setPending(null)}
        actions={
          pending
            ? [
                { title: pending.confirm, onPress: () => void store.change(pending.change) },
                { title: 'Cancel', cancel: true, onPress: () => {} },
              ]
            : []
        }
      />
      <Dialog
        visible={isConfirmingRebuild}
        title={`Rebuild the last ${days} days?`}
        message="The hub works out nights and naps again with today's rules, and replaces the ones it recorded. Sessions you changed or deleted by hand stay as they are. It takes a few seconds."
        onDismiss={() => setConfirmingRebuild(false)}
        actions={[
          { title: 'Rebuild', onPress: () => void store.rebuild() },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
      <Dialog
        visible={problem !== null}
        title="That doesn't fit"
        message={problem}
        onDismiss={() => setProblem(null)}
        actions={[{ title: 'OK', cancel: true, onPress: () => {} }]}
      />
      <SessionsError visible={isFocused} store={store} />
    </Screen>
  );
}

const styles = StyleSheet.create({
  note: { paddingTop: 14, paddingHorizontal: 20 },
  deskNote: { paddingHorizontal: 4 },
});
