/**
 * Every night and nap the hub holds, newest first, by the day it ended.
 * One opens to be fixed; a deleted one stays in its place, to bring back.
 */

import type { Session } from '@bedussi/hub-client';
import { Redirect, useIsFocused } from 'expo-router';
import { useEffect, useState } from 'react';
import { ActivityIndicator, RefreshControl, StyleSheet, View } from 'react-native';

import { Panel } from '@/components/Glass';
import { profileSide } from '@/components/model';
import { Action, LinkRow, Row } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { byWakeDay, clockSpan, hasSessionEdits, kindName, msText, whoNames } from '@/components/sleep/sessionEdits';
import { SessionsError } from '@/components/sleep/SessionsError';
import { useSessions } from '@/components/sleep/useSessions';
import { Caps, T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { moods, useTheme } from '@/design';

export default function AllSessionsScreen() {
  const { colors } = useTheme();
  const { state } = useBed();
  const store = useSessions();
  const isFocused = useIsFocused();
  const [isRefreshing, setRefreshing] = useState(false);

  const { loadSessions } = store;
  useEffect(() => {
    void loadSessions();
  }, [loadSessions]);

  if (!state) return null;
  if (!hasSessionEdits(state)) return <Redirect href="/settings" />;

  /** Whose session it is: the name of the profile on that side, or the side when it has none. */
  const whose = (session: Session) =>
    state.profiles.find((p) => (session.who === 'bed' ? p.zone === 'both' : p.zone !== 'both' && profileSide(p.zone) === session.who))?.name ?? whoNames[session.who];

  const sessions = store.sessions;
  return (
    <Screen
      title="Nights and naps"
      mood={moods.night}
      refreshControl={
        <RefreshControl
          refreshing={isRefreshing}
          tintColor={colors.dim}
          onRefresh={() => {
            setRefreshing(true);
            void loadSessions().finally(() => setRefreshing(false));
          }}
        />
      }
    >
      {sessions === null ? (
        <ActivityIndicator color={colors.dim} style={{ marginTop: 120 }} />
      ) : sessions.length === 0 ? (
        <T variant="subheadline" tone="dim" style={styles.empty}>
          No nights or naps yet.
        </T>
      ) : (
        <View style={{ gap: 8 }}>
          {byWakeDay(sessions).map((group, index) => (
            <View key={group.day} style={{ gap: 8 }}>
              <Caps style={[styles.day, index === 0 && { paddingTop: 8 }]}>
                {new Date(group.day).toLocaleDateString(undefined, { weekday: 'long', day: 'numeric', month: 'short' })}
              </Caps>
              <Panel>
                {group.sessions.map((session, row) => {
                  const where = `${whose(session)} · ${clockSpan(session.inMs, session.outMs)}`;
                  return session.deleted ? (
                    <Row
                      key={session.id}
                      title={`${kindName(session.kind)}, deleted`}
                      titleColor={colors.dim}
                      subtitle={where}
                      icon="trash"
                      showsLine={row > 0}
                      trailing={<Action title="Bring back" disabled={store.saving} onPress={() => void store.restore(session.id)} />}
                    />
                  ) : (
                    <LinkRow
                      key={session.id}
                      title={`${kindName(session.kind)} · ${msText(session.inBedMs)}`}
                      subtitle={where}
                      icon={session.kind === 'night' ? 'moon.fill' : 'sun.max.fill'}
                      showsLine={row > 0}
                      value={session.edited ? 'Edited' : session.dataGap ? 'Data gap' : null}
                      href={{ pathname: '/session/[id]', params: { id: String(session.id) } }}
                    />
                  );
                })}
              </Panel>
            </View>
          ))}
          <T variant="footnote" tone="dim" style={styles.footer}>
            Worked out from when the bed felt someone on it, and not calibrated. What you change or delete here is kept as you left it; the bed&apos;s own readings never change.
          </T>
        </View>
      )}
      <SessionsError visible={isFocused} store={store} />
    </Screen>
  );
}

const styles = StyleSheet.create({
  empty: { textAlign: 'center', paddingTop: 40, paddingHorizontal: 24 },
  day: { paddingTop: 20, paddingLeft: 4 },
  footer: { paddingTop: 16, paddingHorizontal: 4 },
});
