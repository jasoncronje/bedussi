/**
 * Updates in the Hub screen (UpdatePanel.swift): what's new and an install
 * button, the steps while it installs, how the last switch ended, the
 * channel and going back. Installing and going back each wait for the
 * person to confirm.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { UpdateChannel, UpdateLast } from '@bedussi/hub-client';
import { useState, type ReactNode } from 'react';
import { ActivityIndicator, Linking, Platform, Pressable, StyleSheet, View } from 'react-native';

import { iconForSymbol, numeral, useTheme } from '@/design';

import { Dialog } from '../Dialog';
import { Panel } from '../Glass';
import { Action, Row, RowValue } from '../Row';
import { Tap } from '../Press';
import { Caps, T } from '../Text';
import { useNow } from '../useNow';

import { byteCount, dayMonth, relative } from './format';
import { channelNames, type AvailableRelease, type UpdateStep } from './release';
import { useHubAdmin, type Install } from './useHubAdmin';

/** Color.green, as UIKit resolves it in light and dark mode. */
export const systemGreen = (scheme: 'light' | 'dark') => (scheme === 'dark' ? '#30D158' : '#34C759');

export function UpdatePanel({ confirmInstall, confirmRollback }: { confirmInstall: (release: AvailableRelease) => void; confirmRollback: () => void }) {
  const model = useHubAdmin();
  const { update, install } = model;
  return (
    <Panel>
      {install ? <Installing install={install} /> : model.availableRelease ? <Available release={model.availableRelease} onInstall={confirmInstall} /> : <CheckRow />}
      <ChannelRow />
      {update?.last ? <LastRow last={update.last} /> : null}
      {update?.previous && !install ? (
        <Row
          title={`Go back to ${update.previous}`}
          subtitle="The version before this one"
          fitsOneLine
          trailing={<Action title="Go back" onPress={confirmRollback} disabled={!!update.pending} />}
        />
      ) : null}
    </Panel>
  );
}

// MARK: Check

function CheckRow() {
  const model = useHubAdmin();
  const { colors } = useTheme();
  const now = useNow(30000);
  const { offer, isChecking, checkError, checkedAt } = model;

  const title = isChecking
    ? 'Checking for updates'
    : offer?.kind === 'needsNewerApp'
      ? `${offer.release.manifest.version} needs a newer app`
      : offer?.kind === 'upToDate'
        ? 'Up to date'
        : checkError === null
          ? 'Not checked yet'
          : "Couldn't check";

  const subtitle =
    checkError !== null && !isChecking
      ? checkError
      : offer?.kind === 'needsNewerApp'
        ? `Update Bedussi on this phone to ${offer.release.manifest.minAppVersion} or later first.`
        : checkedAt !== null
          ? `Checked ${relative(new Date(checkedAt), now)}`
          : null;

  return (
    <Row
      title={title}
      subtitle={subtitle}
      showsLine={false}
      trailing={isChecking ? <ActivityIndicator color={colors.dim} /> : <Action title="Check" onPress={() => void model.checkForUpdate()} />}
    />
  );
}

// MARK: Available

function Available({ release, onInstall }: { release: AvailableRelease; onInstall: (release: AvailableRelease) => void }) {
  const model = useHubAdmin();
  const { colors } = useTheme();
  const { manifest } = release;
  const published = manifest.published ? new Date(manifest.published) : null;
  const notes = releaseNotes(manifest.notes);
  return (
    <View style={styles.block}>
      <View style={styles.availableTop}>
        <View style={{ flex: 1, gap: 4 }}>
          <Caps>New {manifest.channel === 'nightly' ? 'nightly' : 'version'}</Caps>
          <T style={numeral(28, 'semibold')}>{manifest.version}</T>
        </View>
        {published && !Number.isNaN(published.getTime()) ? (
          <T variant="subheadline" tone="dim">
            {dayMonth(published)}
          </T>
        ) : null}
      </View>
      {notes ? (
        <T variant="subheadline" color={colors.ink} style={{ opacity: 0.85 }} numberOfLines={8}>
          {notes}
        </T>
      ) : null}
      {release.pageUrl ? (
        <Tap onPress={() => void Linking.openURL(release.pageUrl!)} accessibilityRole="link" style={{ alignSelf: 'flex-start' }}>
          <T variant="subheadline" weight="semibold" color={colors.accent}>
            Release notes on GitHub
          </T>
        </Tap>
      ) : null}
      <PrimaryButton title={`Install ${manifest.version}`} onPress={() => onInstall(release)} disabled={!!model.update?.pending} />
      <T variant="footnote" tone="dim">
        Downloads to this phone ({byteCount(manifest.size)}), then goes to the hub, which checks its signature.
      </T>
    </View>
  );
}

/** The one filled button on a screen: the action it exists for (PrimaryStyle). */
function PrimaryButton({ title, onPress, disabled }: { title: string; onPress: () => void; disabled?: boolean }) {
  const { colors, scheme } = useTheme();
  return (
    <Pressable onPress={onPress} disabled={disabled} accessibilityRole="button" accessibilityState={{ disabled }}>
      {({ pressed }) => (
        <View style={[styles.primary, { backgroundColor: colors.ink, opacity: (disabled ? 0.3 : 1) * (pressed ? 0.7 : 1) }]}>
          <T weight="semibold" color={scheme === 'dark' ? '#000000' : '#FFFFFF'}>
            {title}
          </T>
        </View>
      )}
    </Pressable>
  );
}

/**
 * The release notes as shown: inline Markdown, without the quoted
 * disclosure banner GitHub notes start with.
 */
function releaseNotes(text: string | null | undefined): ReactNode[] | null {
  if (!text) return null;
  const body = text
    .split('\n')
    .filter((line) => !line.startsWith('>'))
    .map((line) => (line.startsWith('- ') ? `• ${line.slice(2)}` : line))
    .join('\n')
    .trim();
  if (!body) return null;
  return inlineMarkdown(body);
}

/** **bold**, *italic* or _italic_, `code` and [links](url), as nested text. */
function inlineMarkdown(text: string): ReactNode[] {
  const pattern = /\*\*(.+?)\*\*|\*(.+?)\*|_(.+?)_|`(.+?)`|\[(.+?)\]\((.+?)\)/g;
  const parts: ReactNode[] = [];
  let at = 0;
  let key = 0;
  for (let m = pattern.exec(text); m; m = pattern.exec(text)) {
    if (m.index > at) parts.push(text.slice(at, m.index));
    if (m[1] !== undefined) parts.push(<T key={key++} variant="subheadline" weight="semibold" style={styles.inherit}>{m[1]}</T>);
    else if (m[2] !== undefined || m[3] !== undefined) parts.push(<T key={key++} variant="subheadline" style={[styles.inherit, { fontStyle: 'italic' }]}>{m[2] ?? m[3]}</T>);
    else if (m[4] !== undefined) parts.push(<T key={key++} variant="subheadline" style={[styles.inherit, { fontFamily: mono }]}>{m[4]}</T>);
    else if (m[5] !== undefined) {
      const url = m[6]!;
      parts.push(
        <T key={key++} variant="subheadline" style={[styles.inherit, { textDecorationLine: 'underline' }]} onPress={() => void Linking.openURL(url)}>
          {m[5]}
        </T>,
      );
    }
    at = m.index + m[0].length;
  }
  if (at < text.length) parts.push(text.slice(at));
  return parts;
}

const mono = Platform.select({ web: 'ui-monospace, Menlo, monospace', default: 'monospace' });

// MARK: Installing

const steps: [UpdateStep, string][] = [
  ['downloading', 'Download'],
  ['sending', 'Send to the hub'],
  ['switching', 'Switch'],
  ['waiting', 'Restart and confirm'],
];

function Installing({ install }: { install: Install }) {
  const model = useHubAdmin();
  switch (install.kind) {
    case 'running': {
      const current = Math.max(
        steps.findIndex(([step]) => step === install.step),
        0,
      );
      return (
        <View style={styles.block}>
          <Caps>{install.isRollback ? `Going back to ${install.target}` : `Installing ${install.target}`}</Caps>
          {/* Going back needs no download: the hub keeps the version before. */}
          {steps.map(([, title], index) =>
            install.isRollback && index < 2 ? null : (
              <StepRow key={title} title={title} state={index < current ? 'done' : index === current ? 'now' : 'later'} />
            ),
          )}
          <T variant="footnote" tone="dim">
            Keep the app open. The hub goes back to the version before by itself if the new one doesn&apos;t start within 90 seconds.
          </T>
        </View>
      );
    }
    case 'finished':
      return <Result last={install.last} />;
    case 'failed':
      return (
        <Row title="Not installed" subtitle={install.message} showsLine={false} trailing={<Action title="OK" onPress={model.dismissInstall} />} />
      );
  }
}

function StepRow({ title, state }: { title: string; state: 'done' | 'now' | 'later' }) {
  const { colors } = useTheme();
  return (
    <View style={styles.step} accessible accessibilityLabel={title}>
      <View style={styles.stepIcon}>
        {state === 'done' ? (
          <Ionicons name={iconForSymbol('checkmark.circle.fill')} size={20} color={colors.ink} />
        ) : state === 'now' ? (
          <ActivityIndicator size="small" color={colors.dim} />
        ) : (
          <Ionicons name={iconForSymbol('circle')} size={20} color={colors.faint} />
        )}
      </View>
      <T tone={state === 'later' ? 'dim' : 'ink'}>{title}</T>
    </View>
  );
}

function Result({ last }: { last: UpdateLast | null }) {
  const model = useHubAdmin();
  const { colors, scheme } = useTheme();
  const back = last?.result === 'rolledBack';
  return (
    <View style={[styles.block, styles.result]}>
      <Ionicons
        name={iconForSymbol(back ? 'arrow.uturn.backward.circle.fill' : 'checkmark.circle.fill')}
        size={26}
        color={back ? colors.warm : systemGreen(scheme)}
      />
      <View style={{ flex: 1, gap: 4 }}>
        <T weight="semibold">{back ? `Went back to ${last?.from ?? 'the version before'}` : `Now on ${last?.to ?? 'the new version'}`}</T>
        <T variant="subheadline" tone="dim">
          {back ? `${last?.to ?? 'The new version'} didn't start: ${last?.reason ?? 'no reason given'}.` : 'The hub restarted and confirmed it.'}
        </T>
      </View>
      <Action title="OK" onPress={model.dismissInstall} />
    </View>
  );
}

// MARK: Channel and history

function ChannelRow() {
  const model = useHubAdmin();
  const [isChoosing, setChoosing] = useState(false);
  const channel = model.update?.channel;
  const choose = (next: UpdateChannel) => () => void model.setChannel(next);
  return (
    <>
      <Tap onPress={() => setChoosing(true)} disabled={model.isInstalling} accessibilityRole="button" accessibilityValue={{ text: channel ? channelNames[channel] : '' }}>
        <View style={{ opacity: model.isInstalling ? 0.4 : 1 }}>
          <Row
            title="Channel"
            subtitle={channel === 'nightly' ? 'A build of the latest code each night' : 'Tested releases'}
            trailing={<RowValue text={channel ? channelNames[channel] : '–'} />}
          />
        </View>
      </Tap>
      <Dialog
        visible={isChoosing}
        title="Channel"
        onDismiss={() => setChoosing(false)}
        actions={[
          { title: channel === 'stable' ? `✓ ${channelNames.stable}` : channelNames.stable, onPress: choose('stable') },
          { title: channel === 'nightly' ? `✓ ${channelNames.nightly}` : channelNames.nightly, onPress: choose('nightly') },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
    </>
  );
}

function LastRow({ last }: { last: UpdateLast }) {
  const { colors } = useTheme();
  const isRolledBack = last.result === 'rolledBack';
  const when = dayMonth(new Date(last.atMs));
  const what = last.kind === 'rollback' ? `Went back ${last.from} → ${last.to}` : `${last.from} → ${last.to}`;
  return (
    <Row
      title="Last update"
      subtitle={isRolledBack ? `${what} · rolled back: ${last.reason ?? 'no reason given'}` : `${what} · ${when}`}
      // Dev versions (0.2.0-dev.g05362e1) are long: one line, as iOS shows it. A rollback's reason may wrap.
      fitsOneLine={!isRolledBack}
      trailing={<T color={isRolledBack ? colors.warm : colors.ink}>{isRolledBack ? 'Rolled back' : 'Installed'}</T>}
    />
  );
}

const styles = StyleSheet.create({
  block: { paddingVertical: 12, gap: 12 },
  availableTop: { flexDirection: 'row', alignItems: 'baseline' },
  primary: { minHeight: 48, borderRadius: 12, alignItems: 'center', justifyContent: 'center' },
  step: { flexDirection: 'row', alignItems: 'center', gap: 12 },
  stepIcon: { width: 22, alignItems: 'center' },
  result: { flexDirection: 'row', alignItems: 'flex-start' },
  inherit: {},
});
