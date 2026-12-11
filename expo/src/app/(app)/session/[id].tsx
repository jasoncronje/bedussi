/**
 * One night or nap, to fix what the sensor got wrong (docs/SESSIONS.md,
 * "Hand edits"): flip night and nap, move the in and out times, delete it
 * or bring it back. Each change goes to the hub at once; "Put back" undoes
 * the edits and a deleted session stays on the hub to be brought back.
 */

import type { Session, SessionEdit } from '@bedussi/hub-client';
import { Redirect, router, useIsFocused, useLocalSearchParams } from 'expo-router';
import { useEffect, useState } from 'react';
import { ActivityIndicator, StyleSheet, View } from 'react-native';

import { Picker } from '@/components/Controls';
import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { profileSide } from '@/components/model';
import { Action, LinkRow, Row, SectionLabel } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { clockSpan, dayClock, exitsText, hasSessionEdits, kindName, minutesOfDay, msText, nearestAt, timesProblem, whoNames } from '@/components/sleep/sessionEdits';
import { SessionsError } from '@/components/sleep/SessionsError';
import { useSessions } from '@/components/sleep/useSessions';
import { T } from '@/components/Text';
import { TimeSheet } from '@/components/TimeSheet';
import { useBed } from '@/components/useBed';
import { useDesktopScale } from '@/desktop/useDesktop';
import { moods, useTheme } from '@/design';

export default function SessionScreen() {
  const { colors } = useTheme();
  const { state } = useBed();
  const store = useSessions();
  const desk = useDesktopScale();
  const isFocused = useIsFocused();
  const params = useLocalSearchParams<{ id: string }>();
  const id = Number(params.id);
  const session = store.sessions?.find((s) => s.id === id) ?? null;
  const [isMissing, setMissing] = useState(false);
  const [editing, setEditing] = useState<'in' | 'out' | null>(null);
  const [isConfirmingDelete, setConfirmingDelete] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const { find } = store;
  useEffect(() => {
    if (!Number.isFinite(id)) return;
    let live = true;
    void find(id).then((found) => live && setMissing(found === null));
    return () => {
      live = false;
    };
  }, [find, id]);

  if (!state) return null;
  if (!hasSessionEdits(state)) return <Redirect href="/settings" />;

  if (!session) {
    return (
      <Screen title="Session" mood={moods.night}>
        {isMissing || !Number.isFinite(id) ? (
          <T tone="dim" style={{ marginTop: 120, textAlign: 'center' }}>
            That session is no longer here
          </T>
        ) : (
          <ActivityIndicator color={colors.dim} style={{ marginTop: 120 }} />
        )}
        <SessionsError visible={isFocused} store={store} />
      </Screen>
    );
  }

  const name = kindName(session.kind);
  const profile = state.profiles.find((p) => (session.who === 'bed' ? p.zone === 'both' : p.zone !== 'both' && profileSide(p.zone) === session.who));
  const whose = profile ? `${whoNames[session.who]} · ${profile.name}` : whoNames[session.who];
  const day = new Date(session.outMs).toLocaleDateString(undefined, { weekday: 'long', day: 'numeric', month: 'long' });
  const original = session.original ?? null;
  const edit = (change: SessionEdit) => void store.edit(session.id, change);

  /** A new time of day for one end, on the day nearest the old one. */
  const retime = (end: 'in' | 'out', minutes: number) => {
    const inMs = end === 'in' ? nearestAt(session.inMs, minutes) : session.inMs;
    const outMs = end === 'out' ? nearestAt(session.outMs, minutes) : session.outMs;
    if (inMs === session.inMs && outMs === session.outMs) return;
    const bad = timesProblem(inMs, outMs);
    if (bad) return setProblem(bad);
    edit(end === 'in' ? { inMs } : { outMs });
  };

  const facts = [msText(session.inBedMs) + ' in bed', exitsText(session), session.dataGap ? 'data gap' : null, session.source === 'hub' ? null : 'imported'].filter(Boolean).join(' · ');

  return (
    <Screen title={name} mood={moods.night}>
      <SectionLabel first={desk}>{day}</SectionLabel>
      {session.deleted ? (
        <DeletedPanel session={session} whose={whose} facts={facts} saving={store.saving} onRestore={() => void store.restore(session.id)} />
      ) : (
        <>
          <Panel>
            <Row
              title="Counts as"
              showsLine={false}
              trailing={
                <View style={styles.kind}>
                  <Picker
                    options={[
                      { value: 'night', name: 'Night' },
                      { value: 'nap', name: 'Nap' },
                    ]}
                    selection={session.kind}
                    onSelect={(kind) => kind !== session.kind && edit({ kind })}
                  />
                </View>
              }
            />
            <LinkRow title="In bed" value={dayClock(session.inMs)} onPress={() => setEditing('in')} />
            <LinkRow title="Out of bed" value={dayClock(session.outMs)} onPress={() => setEditing('out')} />
          </Panel>
          <T variant="footnote" tone="dim" style={[styles.note, desk && styles.deskNote]}>
            {whose}. {facts}.
          </T>

          {original ? (
            <>
              <SectionLabel>Changed by hand</SectionLabel>
              <Panel>
                <Row
                  title="As the bed recorded it"
                  subtitle={`${kindName(original.kind)} · ${dayClock(original.inMs)} to ${dayClock(original.outMs)}`}
                  showsLine={false}
                  trailing={
                    <Action
                      title="Put back"
                      disabled={store.saving || (original.kind === session.kind && original.inMs === session.inMs && original.outMs === session.outMs)}
                      onPress={() => edit({ kind: original.kind, inMs: original.inMs, outMs: original.outMs })}
                    />
                  }
                />
              </Panel>
            </>
          ) : null}

          <SectionLabel>Remove</SectionLabel>
          <Panel>
            <T color={colors.red} style={[styles.destructive, desk && styles.deskDestructive]} onPress={() => setConfirmingDelete(true)} accessibilityRole="button">
              Delete this {name.toLowerCase()}
            </T>
          </Panel>
          <T variant="footnote" tone="dim" style={[styles.note, desk && styles.deskNote]}>
            For a pet on the bed, or an hour sitting up reading. The hub keeps it marked as deleted, so it can be brought back from Nights and naps.
          </T>
        </>
      )}

      <TimeSheet
        visible={editing !== null}
        title={editing === 'out' ? 'Out of bed' : 'In bed'}
        minutes={minutesOfDay(editing === 'out' ? session.outMs : session.inMs)}
        onCancel={() => setEditing(null)}
        onDone={(minutes) => {
          const end = editing;
          setEditing(null);
          if (end) retime(end, minutes);
        }}
      />
      <Dialog
        visible={isConfirmingDelete}
        title={`Delete this ${name.toLowerCase()}?`}
        message={`${day}, ${clockSpan(session.inMs, session.outMs)}. It leaves Sleep and a rebuild won't bring it back. You can bring it back yourself from Nights and naps.`}
        onDismiss={() => setConfirmingDelete(false)}
        actions={[
          {
            title: 'Delete',
            destructive: true,
            onPress: () =>
              void store.remove(session.id).then((gone) => {
                if (gone && router.canGoBack()) router.back();
              }),
          },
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

/** A deleted session: what it was, and the way back. Nothing else can change until then. */
function DeletedPanel({ session, whose, facts, saving, onRestore }: { session: Session; whose: string; facts: string; saving: boolean; onRestore: () => void }) {
  const desk = useDesktopScale();
  return (
    <>
      <Panel>
        <Row title="Deleted" subtitle={`${dayClock(session.inMs)} to ${dayClock(session.outMs)}`} icon="trash" showsLine={false} trailing={<Action title="Bring back" disabled={saving} onPress={onRestore} />} />
      </Panel>
      <T variant="footnote" tone="dim" style={[styles.note, desk && styles.deskNote]}>
        {whose}. {facts}. It is left out of Sleep, and a rebuild leaves it alone.
      </T>
    </>
  );
}

const styles = StyleSheet.create({
  kind: { width: 168 },
  note: { paddingTop: 14, paddingHorizontal: 20 },
  deskNote: { paddingHorizontal: 4 },
  destructive: { minHeight: 56, lineHeight: 56 },
  deskDestructive: { minHeight: 48, lineHeight: 48 },
});
