/**
 * Settings → the hub: what runs, updates, its log, the phones paired with
 * it, a copy of its data, and a restart (HubView.swift, PRD 5.13, 5.16).
 */

import { useIsFocused } from 'expo-router';
import { useEffect, useState } from 'react';
import { ActivityIndicator, RefreshControl, StyleSheet, View } from 'react-native';

import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { FlashRow } from '@/components/hub/FlashRow';
import { byteCount, dayMonthTime, duration, timeWithSeconds } from '@/components/hub/format';
import { channelNames, isDev, isNightly, parseVersion, versionCore, type AvailableRelease } from '@/components/hub/release';
import { systemGreen, UpdatePanel } from '@/components/hub/UpdatePanel';
import { useHubAdmin } from '@/components/hub/useHubAdmin';
import { Tap } from '@/components/Press';
import { Action, LinkRow, Row, SectionLabel } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { Caps, T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { useNow } from '@/components/useNow';
import { useDesktopScale } from '@/desktop/useDesktop';
import { numeral, useTheme } from '@/design';
import { LoggerChecks, LoggerUpdates, useLoggerUpdates } from '@/web/HubLogger';

export default function HubScreen() {
  const { colors, scheme } = useTheme();
  const { hub, state, isOffline, isReadOnly } = useBed();
  const model = useHubAdmin();
  const [confirmingInstall, setConfirmingInstall] = useState<AvailableRelease | null>(null);
  const [isConfirmingRollback, setConfirmingRollback] = useState(false);
  const [isConfirmingRestart, setConfirmingRestart] = useState(false);
  const [isExporting, setExporting] = useState(false);
  const [isRefreshing, setRefreshing] = useState(false);
  const isFocused = useIsFocused();
  const now = useNow();
  /** On the web the logger updates the hub (the browser can't fetch GitHub releases itself). */
  const viaLogger = useLoggerUpdates();
  /** The desktop layout: the version and its updates on the left; status, checks and tools on the right. */
  const desk = useDesktopScale();

  const { refresh, loadDevices } = model;
  const hasDevices = model.devices !== null;
  useEffect(() => {
    void refresh();
  }, [refresh]);
  useEffect(() => {
    if (!hasDevices) void loadDevices();
    // Only on first show, like the panel's .task.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loadDevices]);

  // MARK: Header

  const versionString = model.update?.version ?? model.logs?.version ?? state?.hub.version ?? '';
  const version = parseVersion(versionString);
  /** The channel, or what kind of build it is when it isn't a release. */
  const versionDetail =
    version && isDev(version)
      ? `Local build · ${version.prerelease.slice(1).join('.').replace(/^g/, '')}`
      : version && isNightly(version)
        ? `Nightly · ${version.prerelease.slice(1).join('.')}`
        : model.update
          ? channelNames[model.update.channel]
          : '';

  const health: { color: string; text: string } = (() => {
    if (model.isRestarting) return { color: colors.faint, text: 'Restarting…' };
    if (model.install?.kind === 'running') return { color: colors.faint, text: 'Updating…' };
    if (isOffline) return { color: colors.warm, text: 'Not answering' };
    const parts = [isReadOnly ? 'Watching · Eight Sleep runs the bed' : 'In control'];
    if (model.logs) parts.push(`up ${duration(model.logs.nowMs - model.logs.startedMs)}`);
    return { color: systemGreen(scheme), text: parts.join(' · ') };
  })();

  // MARK: Status

  const frank = model.logs?.frank;
  const frankStatus = !frank
    ? '–'
    : frank.connected === true || (frank.connected === null && frank.up === true)
      ? 'Running'
      : frank.connected === false
        ? 'Not connected'
        : frank.up === false
          ? 'Down'
          : '–';
  const frankDetail = (() => {
    const beat = model.logs?.frank.heartbeatMs;
    if (beat === null || beat === undefined || !model.logs) return 'frank';
    const age = model.logs.nowMs - beat;
    return age < 10_000 ? 'frank · heartbeat just now' : `frank · last heartbeat ${duration(age)} ago`;
  })();

  const offset = model.clockOffset;
  const clockStatus = offset === null ? '–' : Math.abs(offset) < 30_000 ? 'In step' : `${duration(Math.abs(offset))} ${offset > 0 ? 'ahead' : 'behind'}`;
  const clockDetail = model.logs ? `Hub says ${timeWithSeconds(new Date(model.logs.nowMs))}` : null;

  const storage = model.storage;
  const storageDetail = (() => {
    if (!storage) return null;
    const oldest = storage.stats.oldestMs;
    if (oldest === null) return `Nothing recorded yet · keeps ${storage.retentionDays} days`;
    const days = Math.max(1, Math.floor((now.getTime() - oldest) / 86_400_000 + 0.5));
    return `${Math.min(days, storage.retentionDays)} of ${storage.retentionDays} days of sensor data`;
  })();

  const exportData = async () => {
    setExporting(true);
    try {
      await model.export();
    } finally {
      setExporting(false);
    }
  };

  const tabular = { fontVariant: ['tabular-nums' as const] };

  // MARK: Parts

  const versionAndUpdates = (
    <>
        <View style={styles.header}>
          <Caps>{hub.hubName ?? state?.hub.name ?? ''}</Caps>
          <View style={styles.versionLine}>
            <T style={[numeral(44, 'semibold'), { flexShrink: 1 }]} numberOfLines={1} adjustsFontSizeToFit minimumFontScale={0.5}>
              {version ? versionCore(version) : versionString === '' ? '–' : versionString}
            </T>
            <T variant="subheadline" weight="semibold" tone="dim" numberOfLines={1}>
              {versionDetail}
            </T>
          </View>
          <View style={styles.health}>
            <View style={[styles.dot, { backgroundColor: health.color }]} accessibilityElementsHidden importantForAccessibility="no" />
            <T variant="subheadline" tone="dim">
              {health.text}
            </T>
          </View>
        </View>

        {viaLogger ? (
          <LoggerUpdates />
        ) : model.hasUpdates ? (
          <>
            <SectionLabel>Updates</SectionLabel>
            <UpdatePanel confirmInstall={setConfirmingInstall} confirmRollback={() => setConfirmingRollback(true)} />
          </>
        ) : null}
    </>
  );

  const statusAndTools = (
    <>
        <SectionLabel first={desk}>Status</SectionLabel>
        <Panel>
          <Row title="Bed controller" subtitle={frankDetail} showsLine={false} trailing={<T>{frankStatus}</T>} />
          <Row title="Clock" subtitle={clockDetail} trailing={<T style={tabular}>{clockStatus}</T>} />
          {storage ? <Row title="Storage" subtitle={storageDetail} trailing={<T style={tabular}>{byteCount(storage.stats.fileBytes)}</T>} /> : null}
          {storage?.flash ? <FlashRow flash={storage.flash} /> : null}
          {model.logs ? <Row title="Running since" trailing={<T style={tabular}>{dayMonthTime(new Date(model.logs.startedMs))}</T>} /> : null}
        </Panel>
        {storage?.flash && storage.flash.level !== 'good' ? (
          <T variant="footnote" tone="dim" style={styles.footer}>
            Worn flash can fail without warning. Export your data now and then.
          </T>
        ) : null}

        <LoggerChecks />

        <SectionLabel>Tools</SectionLabel>
        <Panel>
          {model.hasLogs ? <LinkRow title="Logs" icon="text.alignleft" showsLine={false} href="/hub/logs" /> : null}
          <LinkRow
            title="Paired phones"
            icon="iphone"
            showsLine={model.hasLogs}
            href="/hub/devices"
            value={model.devices ? String(model.devices.devices.length) : null}
          />
          <Tap onPress={() => void exportData()} disabled={isExporting} accessibilityRole="button">
            <Row
              title="Export data"
              subtitle="One SQLite file"
              icon="square.and.arrow.up"
              trailing={isExporting ? <ActivityIndicator color={colors.dim} /> : null}
            />
          </Tap>
          <Row
            title="Restart the hub"
            icon="arrow.clockwise"
            trailing={
              <Action
                title={model.isRestarting ? 'Restarting' : 'Restart'}
                onPress={() => setConfirmingRestart(true)}
                disabled={model.isRestarting || model.isInstalling || isOffline}
              />
            }
          />
        </Panel>
        <T variant="footnote" tone="dim" style={styles.footer}>
          Restarting or updating never switches the bed off. It keeps its setting until the hub is back.
        </T>
    </>
  );

  return (
    <Screen
      title="Hub"
      desktopWide
      refreshControl={
        <RefreshControl
          refreshing={isRefreshing}
          tintColor={colors.dim}
          onRefresh={() => {
            setRefreshing(true);
            void refresh().finally(() => setRefreshing(false));
          }}
        />
      }
    >
      {desk ? (
        <View style={styles.columns}>
          <View style={styles.column}>{versionAndUpdates}</View>
          <View style={styles.column}>{statusAndTools}</View>
        </View>
      ) : (
        <>
          {versionAndUpdates}
          {statusAndTools}
        </>
      )}

      <Dialog
        visible={confirmingInstall !== null}
        title={`Install ${confirmingInstall?.manifest.version ?? ''}?`}
        message={
          confirmingInstall
            ? `The hub restarts on ${confirmingInstall.manifest.version}. The bed keeps its setting meanwhile. If the new version doesn't start, the hub goes back to ${model.update?.version ?? 'this one'} by itself.`
            : null
        }
        onDismiss={() => setConfirmingInstall(null)}
        actions={
          confirmingInstall
            ? [
                { title: `Install ${confirmingInstall.manifest.version}`, onPress: () => void model.startInstall(confirmingInstall) },
                { title: 'Cancel', cancel: true, onPress: () => {} },
              ]
            : []
        }
      />
      <Dialog
        visible={isConfirmingRollback}
        title={`Go back to ${model.update?.previous ?? ''}?`}
        message="The hub restarts on the version before, with its data as it was before the update. The bed keeps its setting meanwhile."
        onDismiss={() => setConfirmingRollback(false)}
        actions={[
          { title: 'Go back', onPress: () => void model.rollback() },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
      <Dialog
        visible={isConfirmingRestart}
        title="Restart the hub?"
        message="The hub program starts again, which takes about 10 seconds. The bed keeps its setting meanwhile."
        onDismiss={() => setConfirmingRestart(false)}
        actions={[
          { title: 'Restart', onPress: () => void model.restart() },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
      <Dialog
        visible={isFocused && model.errorMessage !== null}
        title="That didn't work"
        message={model.errorMessage}
        onDismiss={model.dismissError}
        actions={[{ title: 'OK', cancel: true, onPress: () => {} }]}
      />
    </Screen>
  );
}

const styles = StyleSheet.create({
  header: { gap: 6, paddingHorizontal: 20, paddingTop: 12 },
  versionLine: { flexDirection: 'row', alignItems: 'baseline', gap: 10 },
  health: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  footer: { paddingTop: 14, paddingHorizontal: 20 },
  columns: { flexDirection: 'row', gap: 32, alignItems: 'flex-start' },
  column: { flex: 1, minWidth: 0 },
});
