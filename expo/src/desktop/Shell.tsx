/**
 * The desktop layout's frame (mockup A): a sidebar with the sections, and
 * the page beside it. The sidebar's foot says whether the logger records and
 * whether the hub's checks pass.
 */

import { Link, usePathname } from 'expo-router';
import { useState, type ReactNode } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';

import { AlarmOverlay } from '@/components/alarms/AlarmRinging';
import { T } from '@/components/Text';
import { useTheme } from '@/design';
import { useLogger, type HubDiagnostics, type LoggerStatus } from '@/web/loggerApi';

import { sectionOf, sections, type Section } from './sections';
import { DCaps, Dot, dtext, useDesk } from './ui';
import { DesktopScale } from './useDesktop';

/** The Bedussi mark, as on the landing page. */
function Mark({ color }: { color: string }) {
  return (
    <svg viewBox="0 0 256 256" width={20} height={20} aria-hidden="true">
      <path fill={color} fillRule="evenodd" d="M37 36h48v80h80a44 44 0 0 1 44 44v60H37zM85 156v24h80a12 12 0 0 0 0-24z" />
    </svg>
  );
}

export function useRecording() {
  const { data, error } = useLogger<LoggerStatus>('/api/status', 30_000);
  const ok = data ? data.recording : error ? false : null;
  const rate = data?.rawMBPerHourToday ?? data?.rawMBLastHour ?? null;
  const text = !data ? (error ? 'Recording · no answer' : 'Recording') : data.recording ? `Recording · ${rate === null ? '–' : `${Math.round(rate)} MB/h`}` : 'Not recording';
  return { ok, text };
}

export function useHubChecks() {
  const { data, error } = useLogger<HubDiagnostics>('/api/hub', 60_000);
  if (!data) return { ok: error ? false : null, text: error ? 'Hub · no answer' : 'Hub' };
  if (data.errors.state || data.errors.hub) return { ok: false, text: 'Hub · not reachable' };
  const bad = (data.checks ?? []).filter((c) => c.ok === false).length;
  return bad ? { ok: false, text: `Hub · ${bad} ${bad === 1 ? 'problem' : 'problems'}` } : { ok: true, text: 'Hub · all checks pass' };
}

function Item({ section, on, dot }: { section: Section; on: boolean; dot?: ReactNode }) {
  const desk = useDesk();
  const [hovered, setHovered] = useState(false);
  return (
    <Link href={section.href} asChild>
      <Pressable
        accessibilityRole="link"
        accessibilityState={{ selected: on }}
        onHoverIn={() => setHovered(true)}
        onHoverOut={() => setHovered(false)}
        style={{ ...styles.item, backgroundColor: on || hovered ? desk.key : 'transparent' }}
      >
        <T style={dtext(14, on ? 'semibold' : 'medium', 20)} color={on ? desk.colors.ink : desk.dim}>
          {section.label}
        </T>
        {dot}
      </Pressable>
    </Link>
  );
}

export function Shell({ children }: { children: ReactNode }) {
  const { colors } = useTheme();
  const path = usePathname();
  const current = sectionOf(path);
  const recording = useRecording();
  const hub = useHubChecks();
  return (
    <DesktopScale.Provider value>
      <View style={[styles.app, { backgroundColor: colors.background }]}>
        <View style={[styles.sidebar, { borderRightColor: colors.line, backgroundColor: colors.background }]} accessibilityRole="navigation">
          <View style={styles.brand}>
            <Mark color={colors.ink} />
            <T style={dtext(16, 'bold', 20)}>Bedussi</T>
          </View>
          {sections.map((s, i) => {
            const heading = s.group !== (sections[i - 1]?.group ?? null) ? s.group : null;
            return (
              <View key={s.href}>
                {heading ? <DCaps style={styles.group}>{heading}</DCaps> : null}
                <Item section={s} on={current?.href === s.href} dot={s.href === '/recording' && recording.ok !== null ? <Dot ok={recording.ok} /> : null} />
              </View>
            );
          })}
          <View style={{ flex: 1 }} />
          <View style={[styles.foot, { borderTopColor: colors.line }]}>
            {[recording, hub].map((line) => (
              <View key={line.text} style={styles.footLine}>
                <Dot ok={line.ok} />
                <T style={[dtext(12, 'regular', 22), { fontVariant: ['tabular-nums'] }]} tone="dim" numberOfLines={1}>
                  {line.text}
                </T>
              </View>
            ))}
          </View>
        </View>
        <View style={styles.main}>
          {children}
          <AlarmOverlay />
        </View>
      </View>
    </DesktopScale.Provider>
  );
}

const styles = StyleSheet.create({
  app: { flex: 1, flexDirection: 'row' },
  sidebar: { width: 224, paddingVertical: 22, paddingHorizontal: 14, borderRightWidth: StyleSheet.hairlineWidth, zIndex: 2 },
  brand: { flexDirection: 'row', alignItems: 'center', gap: 10, paddingHorizontal: 10, paddingBottom: 22 },
  item: { height: 34, paddingHorizontal: 10, borderRadius: 8, flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between' },
  group: { marginTop: 20, marginHorizontal: 10, marginBottom: 6 },
  foot: { borderTopWidth: StyleSheet.hairlineWidth, paddingTop: 12, paddingHorizontal: 10 },
  footLine: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  main: { flex: 1, overflow: 'hidden' },
});
