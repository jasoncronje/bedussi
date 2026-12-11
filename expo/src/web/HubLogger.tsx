/**
 * The logger's half of the Hub page on the web (logger/hubadmin.py): the
 * hub checks it reads, and hub updates it fetches from GitHub on the
 * browser's behalf. Check is open; install and rollback need the admin token
 * (BEDUSSI_ADMIN_TOKEN), kept in this browser. Renders nothing where no
 * logger answers (a web build served some other way).
 */

import { useState } from 'react';
import { Platform, StyleSheet, TextInput, View } from 'react-native';

import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { ReleaseNotes } from '@/components/hub/ReleaseNotes';
import { systemGreen } from '@/components/hub/UpdatePanel';
import { Action, Row, SectionLabel } from '@/components/Row';
import { T, useBodyText } from '@/components/Text';
import { useTheme } from '@/design';

import { adminToken, LoggerError, loggerPost, setLogger, useLogger, type HubDiagnostics, type LoggerUpdateView } from './loggerApi';

const UPDATE = '/api/hub/update';

function when(ms: number | null | undefined): string {
  if (!ms) return '';
  return new Date(ms).toLocaleString(undefined, { weekday: 'short', day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' });
}

function Dot({ ok }: { ok: boolean | null }) {
  const { colors, scheme } = useTheme();
  const color = ok === true ? systemGreen(scheme) : ok === false ? colors.warm : colors.faint;
  return <View style={[styles.dot, { backgroundColor: color }]} accessibilityElementsHidden importantForAccessibility="no" />;
}

/** The logger's checks of the hub, problems first. */
export function LoggerChecks() {
  const { data } = useLogger<HubDiagnostics>(Platform.OS === 'web' ? '/api/hub' : null, 60_000);
  const checks = data?.checks;
  if (!checks?.length) return null;
  const sorted = [...checks].sort((a, b) => Number(a.ok !== false) - Number(b.ok !== false));
  const errors = Object.entries(data?.errors ?? {});
  return (
    <>
      <SectionLabel>Checks</SectionLabel>
      <Panel>
        {sorted.map((c, i) => (
          <Row
            key={c.name}
            title={c.name}
            subtitle={c.detail}
            showsLine={i > 0}
            trailing={
              <View style={styles.value}>
                <T tone={c.ok === false ? 'warm' : 'ink'} numberOfLines={1} style={styles.valueText}>
                  {c.value}
                </T>
                <Dot ok={c.ok} />
              </View>
            }
          />
        ))}
        {errors.map(([what, message]) => (
          <Row key={what} title={`Couldn't read ${what}`} subtitle={message} trailing={<Dot ok={false} />} />
        ))}
      </Panel>
    </>
  );
}

/** Whether the logger offers updates here (then the app's own update panel stays away). */
export function useLoggerUpdates(): boolean {
  const { data } = useLogger<LoggerUpdateView>(Platform.OS === 'web' ? UPDATE : null);
  return data !== undefined;
}

export function LoggerUpdates() {
  const { colors } = useTheme();
  const bodyText = useBodyText();
  const [running, setRunning] = useState(false);
  const { data: u } = useLogger<LoggerUpdateView>(UPDATE, running ? 2000 : 30_000);
  const [hasToken, setHasToken] = useState(() => adminToken.get() !== '');
  const [draft, setDraft] = useState('');
  const [asking, setAsking] = useState<'install' | 'rollback' | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);

  const busy = !!u?.job?.running;
  if (busy !== running) setRunning(busy);
  if (!u) return null;

  const s = u.status ?? {};
  const o = u.offer;
  const rel = o?.release ?? null;
  const job = u.job;

  const post = async (path: string, body?: object) => {
    setProblem(null);
    try {
      setLogger(UPDATE, await loggerPost<LoggerUpdateView>(path, body));
    } catch (e) {
      if (e instanceof LoggerError && e.status === 401) {
        adminToken.set('');
        setHasToken(false);
      }
      setProblem(e instanceof Error ? e.message : String(e));
    }
  };

  const check = async () => {
    setChecking(true);
    await post(`${UPDATE}/check`);
    setChecking(false);
  };

  const offerText = o?.error
    ? o.error
    : !o?.checkedMs
      ? 'Not checked yet'
      : !rel
        ? 'No releases published'
        : rel.newer
          ? `${rel.version} available`
          : `Up to date (newest ${rel.version})`;

  const last = s.last;
  const lastText = !last
    ? 'None yet'
    : last.result === 'installed'
      ? `Installed ${last.to}${last.atMs ? `, ${when(last.atMs)}` : ''}`
      : `Went back to ${last.to}${last.reason ? ` · ${last.reason}` : ''}`;

  const jobText =
    !busy && job?.kind && (job.error || job.result)
      ? job.error
        ? `${job.kind === 'install' ? 'Install' : 'Going back'} failed: ${job.error}`
        : job.result?.result === 'installed'
          ? `Now on ${job.result.to}.`
          : `Went back to ${job.result?.to ?? ''}${job.result?.reason ? `: ${job.result.reason}` : ''}.`
      : null;

  const unlock = () => {
    const token = draft.trim();
    if (!token) return;
    adminToken.set(token);
    setHasToken(true);
    setDraft('');
  };

  return (
    <>
      <SectionLabel>Updates</SectionLabel>
      <Panel>
        <Row title="Running" showsLine={false} trailing={<T>{s.version ?? '–'}</T>} />
        <Row title="Channel" trailing={<T>{s.channel ?? '–'}</T>} />
        <Row
          title={offerText}
          titleColor={o?.error ? colors.warm : undefined}
          subtitle={o?.checkedMs ? `Checked ${when(o.checkedMs)}` : null}
          trailing={busy ? null : <Action title={checking ? 'Checking' : 'Check'} busy={checking} onPress={() => void check()} />}
        />
        {rel?.newer ? (
          <View style={styles.release}>
            <ReleaseNotes text={rel.notes} />
            {rel.pageUrl ? (
              <T
                variant="subheadline"
                weight="semibold"
                color={colors.accent}
                accessibilityRole="link"
                {...({ href: rel.pageUrl, hrefAttrs: { target: '_blank', rel: 'noopener noreferrer' } } as object)}
              >
                Release notes on GitHub
              </T>
            ) : null}
            {rel.minAppVersion ? (
              <T variant="footnote" tone="dim">
                {`Needs the iPhone app ${rel.minAppVersion} or newer.`}
              </T>
            ) : null}
            {!busy && u.adminEnabled && hasToken ? (
              <View style={styles.actions}>
                <Action title={`Install ${rel.version}`} onPress={() => setAsking('install')} />
              </View>
            ) : !busy && u.adminEnabled ? (
              <T variant="footnote" tone="dim">
                Unlock with the admin token below to install it from this page.
              </T>
            ) : null}
          </View>
        ) : null}
        <Row title="Last update" subtitle={lastText} />
        <Row title="Previous version" trailing={<T>{s.previous ?? 'None kept'}</T>} />
        {busy ? <Row title={`${job?.step ?? 'Working'}…`} subtitle="The bed keeps its setting while the hub restarts." /> : null}
        {!busy && !u.adminEnabled ? (
          <Row title="Installing from this page is off" subtitle="Set BEDUSSI_ADMIN_TOKEN on the logger to turn it on, or update from the iPhone app." />
        ) : null}
        {!busy && u.adminEnabled && !hasToken ? (
          <Row
            title="Admin token"
            trailing={
              <View style={styles.token}>
                <TextInput
                  value={draft}
                  onChangeText={setDraft}
                  onSubmitEditing={unlock}
                  secureTextEntry
                  autoComplete="current-password"
                  placeholder="Token"
                  placeholderTextColor={colors.faint}
                  style={[bodyText, styles.field, { color: colors.ink, backgroundColor: colors.key }]}
                />
                <Action title="Unlock" onPress={unlock} disabled={!draft.trim()} />
              </View>
            }
          />
        ) : null}
        {!busy && u.adminEnabled && hasToken ? (
          <View style={styles.actions}>
            {s.previous ? <Action title={`Go back to ${s.previous}`} onPress={() => setAsking('rollback')} /> : null}
            <Action
              title="Lock"
              onPress={() => {
                adminToken.set('');
                setHasToken(false);
              }}
            />
          </View>
        ) : null}
      </Panel>
      {u.statusError || jobText || problem ? (
        <T variant="footnote" tone={problem || u.statusError || job?.error ? 'warm' : 'dim'} style={styles.note}>
          {[u.statusError, jobText, problem].filter(Boolean).join(' ')}
        </T>
      ) : null}

      <Dialog
        visible={asking === 'install'}
        title={`Install ${rel?.version ?? ''}?`}
        message={`The hub restarts on ${rel?.version ?? 'the new version'}. The bed keeps its setting meanwhile. If the new version doesn't start, the hub goes back to ${s.version ?? 'this one'} by itself.`}
        onDismiss={() => setAsking(null)}
        actions={[
          { title: `Install ${rel?.version ?? ''}`, onPress: () => void post(`${UPDATE}/install`, { version: rel?.version }) },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
      <Dialog
        visible={asking === 'rollback'}
        title={`Go back to ${s.previous ?? ''}?`}
        message="The hub restarts on the version before, with its data as it was before the update. The bed keeps its setting meanwhile."
        onDismiss={() => setAsking(null)}
        actions={[
          { title: 'Go back', onPress: () => void post(`${UPDATE}/rollback`) },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
    </>
  );
}

const styles = StyleSheet.create({
  dot: { width: 8, height: 8, borderRadius: 4 },
  value: { flexDirection: 'row', alignItems: 'center', gap: 8, maxWidth: 260 },
  valueText: { flexShrink: 1 },
  token: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  field: { width: 180, height: 32, borderRadius: 8, paddingHorizontal: 10 },
  actions: { flexDirection: 'row', flexWrap: 'wrap', gap: 8, paddingVertical: 12 },
  release: { gap: 10, paddingBottom: 14 },
  note: { paddingTop: 10, paddingHorizontal: 20 },
});
