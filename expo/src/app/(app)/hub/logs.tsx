/**
 * The hub's recent log, newest at the bottom, to read or share
 * (HubLogsView.swift). Laid out like Screen, with its own scroll so it can
 * start at the bottom as ScrollViewReader does.
 */

import { useIsFocused } from 'expo-router';
import { useEffect, useMemo, useRef, useState } from 'react';
import { ActivityIndicator, Platform, RefreshControl, ScrollView, Share, StyleSheet, View, type ScrollViewInstance } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { Segments } from '@/components/Controls';
import { Dialog } from '@/components/Dialog';
import { Glass } from '@/components/Glass';
import { useHubAdmin } from '@/components/hub/useHubAdmin';
import { BarKey, TitleBar } from '@/components/Screen';
import { Ground } from '@/components/Sky';
import { T } from '@/components/Text';
import { DesktopPage } from '@/desktop/DesktopPage';
import { useDesktopScale } from '@/desktop/useDesktop';
import { iconForSymbol, moods, spacing, text, useTheme } from '@/design';

/** One journal line, `journalctl -o short-iso`: time, host, unit, message. */
interface LogLine {
  index: number;
  raw: string;
}

/** The time and the message, without the host and unit. */
function lineParts(raw: string): { time: string | null; message: string } {
  const fields: string[] = [];
  let rest = raw;
  for (let i = 0; i < 3; i++) {
    const space = rest.indexOf(' ');
    if (space < 0) break;
    fields.push(rest.slice(0, space));
    rest = rest.slice(space + 1);
  }
  fields.push(rest);
  if (fields.length !== 4 || !fields[2]!.endsWith(':')) return { time: null, message: raw };
  // short-iso writes the offset as +0000; Date wants +00:00.
  const date = new Date(fields[0]!.replace(/([+-]\d{2})(\d{2})$/, '$1:$2'));
  if (Number.isNaN(date.getTime())) return { time: null, message: raw };
  let message = fields[3]!;
  if (message.startsWith('bedussi-hub: ')) message = message.slice('bedussi-hub: '.length);
  const time = date
    .toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit', second: '2-digit' })
    .replace(/\s?[AaPp]\.?[Mm]\.?$/, '');
  return { time, message };
}

const problemWords = ['error', 'fail', 'cannot', 'could not', "can't", 'panic', 'warning', 'refus', 'rolled back', 'lost'];
const isProblem = (raw: string) => {
  const lower = raw.toLowerCase();
  return problemWords.some((w) => lower.includes(w));
};

const mono = Platform.select({ web: 'ui-monospace, Menlo, monospace', default: 'monospace' });

export default function HubLogsScreen() {
  const { colors } = useTheme();
  const insets = useSafeAreaInsets();
  const isFocused = useIsFocused();
  const desk = useDesktopScale();
  const model = useHubAdmin();
  const [onlyProblems, setOnlyProblems] = useState(false);
  const [isRefreshing, setRefreshing] = useState(false);
  const scroll = useRef<ScrollViewInstance>(null);

  const { loadStatus } = model;
  useEffect(() => {
    void loadStatus();
  }, [loadStatus]);

  const logs = model.logs;
  const lines = useMemo(() => {
    const all: LogLine[] = (logs?.lines ?? []).map((raw, index) => ({ index, raw }));
    return onlyProblems ? all.filter((l) => isProblem(l.raw)) : all;
  }, [logs, onlyProblems]);

  /** The whole log as text, with the journal's error first (HubLogs.text). */
  const shareText = logs ? [...(logs.journalError ? [`journal: ${logs.journalError}`] : []), ...logs.lines].join('\n') : null;

  const shareKey =
    shareText !== null ? (
      <BarKey symbol={iconForSymbol('square.and.arrow.up')} label="Share the log" onPress={() => void Share.share({ message: shareText, title: 'Bedussi hub log' })} />
    ) : null;
  const body = (
    <>
      <View style={styles.segments}>
        <Segments
          options={[
            { value: 'all', name: 'All' },
            { value: 'problems', name: 'Problems' },
          ]}
          selection={onlyProblems ? 'problems' : 'all'}
          onSelect={(v) => setOnlyProblems(v === 'problems')}
        />
      </View>
      {logs?.journalError ? (
        <T variant="subheadline" tone="warm" style={{ paddingBottom: 12 }}>
          The hub couldn&apos;t read its log: {logs.journalError}
        </T>
      ) : null}
      {!logs ? (
        <ActivityIndicator color={colors.dim} style={{ marginTop: 80 }} />
      ) : lines.length === 0 ? (
        <T variant="subheadline" tone="dim" style={{ marginTop: 80, textAlign: 'center' }}>
          {onlyProblems ? `No errors or warnings in the last ${logs.lines.length} lines.` : 'The log is empty.'}
        </T>
      ) : (
        <Glass radius={12} style={styles.log}>
          {lines.map((line) => {
            const parts = lineParts(line.raw);
            const problem = isProblem(line.raw);
            return (
              <View key={line.index} style={styles.line}>
                {parts.time ? (
                  <T selectable style={[styles.mono, { color: colors.dim }]}>
                    {parts.time}
                  </T>
                ) : null}
                <T selectable style={[styles.mono, styles.message, { color: problem ? colors.warm : colors.ink }]}>
                  {parts.message}
                </T>
              </View>
            );
          })}
        </Glass>
      )}
    </>
  );
  const dialog = (
    <Dialog
      visible={isFocused && model.errorMessage !== null}
      title="That didn't work"
      message={model.errorMessage}
      onDismiss={model.dismissError}
      actions={[{ title: 'OK', cancel: true, onPress: () => {} }]}
    />
  );
  const follow = () => scroll.current?.scrollToEnd({ animated: false });

  // The desktop layout: a page beside the sidebar, the log as wide as its lines.
  if (desk) {
    return (
      <>
        <DesktopPage title="Logs" trailing={shareKey} maxWidth={1080} scrollRef={scroll} onContentSizeChange={follow}>
          {body}
        </DesktopPage>
        {dialog}
      </>
    );
  }

  return (
    <View style={styles.fill}>
      <Ground mood={moods.neutral} />
      <View style={{ paddingTop: insets.top }}>
        <TitleBar
          title="Logs"
          trailing={shareKey}
        />
      </View>
      <ScrollView
        ref={scroll}
        style={styles.fill}
        contentContainerStyle={[styles.content, { paddingBottom: spacing.screenBottom + insets.bottom }]}
        showsVerticalScrollIndicator={false}
        // Newest at the bottom: follow it when lines arrive or the filter changes.
        onContentSizeChange={follow}
        refreshControl={
          <RefreshControl
            refreshing={isRefreshing}
            tintColor={colors.dim}
            onRefresh={() => {
              setRefreshing(true);
              void loadStatus().finally(() => setRefreshing(false));
            }}
          />
        }
      >
        <View style={styles.column}>
          {body}
        </View>
      </ScrollView>
      {dialog}
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1 },
  content: { paddingHorizontal: spacing.screenGutter, paddingTop: spacing.screenTop, alignItems: 'center' },
  column: { width: '100%', maxWidth: 720 },
  segments: { maxWidth: 180, paddingHorizontal: 4, paddingBottom: 8 },
  log: { paddingVertical: 8, paddingHorizontal: 14 },
  line: { flexDirection: 'row', alignItems: 'baseline', gap: 10, paddingVertical: 4 },
  mono: { ...text('caption'), fontFamily: mono },
  message: { flex: 1 },
});
