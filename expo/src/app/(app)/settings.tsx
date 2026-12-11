/** Profiles, then what belongs to this phone, then what belongs to the bed (SettingsView.swift). */

import type { Profile } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { useEffect, useState } from 'react';
import { Platform, StyleSheet, View } from 'react-native';

import { Dropdown, ToggleRow } from '@/components/Controls';
import { useHubAdmin } from '@/components/hub/useHubAdmin';
import { Dialog } from '@/components/Dialog';
import { Panel } from '@/components/Glass';
import { Action, Hairline, LinkRow, Row, RowValue, SectionLabel } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { hasSessionEdits } from '@/components/sleep/sessionEdits';
import { T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { useSettings } from '@/components/settings';
import { useDesktopScale } from '@/desktop/useDesktop';
import { isMockHub } from '@/dev/MockHub';
import { useTheme } from '@/design';
import { unitNames, zoneNames, type TemperatureUnit } from '@/design/format';

const isWeb = Platform.OS === 'web';
const units: TemperatureUnit[] = ['scale', 'celsius', 'fahrenheit'];
/** The scale's choices in words, so the row reads as a choice of scale and not a setting of the bed. */
const scaleNames: Record<TemperatureUnit, string> = { scale: 'Levels, −10 to +10', celsius: 'Celsius, °C', fahrenheit: 'Fahrenheit, °F' };

export default function SettingsScreen() {
  const { hub, state, send, canControl, isOffline, isReadOnly } = useBed();
  const settings = useSettings();
  const { colors } = useTheme();
  const [isConfirmingLeave, setConfirmingLeave] = useState(false);
  const [isConfirmingPrime, setConfirmingPrime] = useState(false);
  // The desktop layout has Profiles in its sidebar, so Settings starts with this browser.
  const desk = useDesktopScale();
  const admin = useHubAdmin();
  const { checkIfDue } = admin;
  useEffect(() => {
    void checkIfDue();
  }, [checkIfDue]);
  if (!state) return null;

  const isDemo = isMockHub;
  const hubStatus = isDemo ? 'Demo' : isOffline ? 'Offline' : isReadOnly ? 'Read-only · Eight Sleep runs the bed' : 'In control';
  /** The bed row's second line: the hub's version and how it runs the bed (its name is the title). */
  const hubLine = [state.hub.version === '' ? null : `Hub ${state.hub.version}`, hubStatus].filter(Boolean).join(' · ');

  const subtitle = (profile: Profile) => {
    const parts = [zoneNames[profile.zone]];
    if (profile.isPaused) parts.push('paused');
    for (const conflict of state.profileConflicts) {
      if (!conflict.profileIds.includes(profile.id)) continue;
      const otherID = conflict.profileIds.find((pid) => pid !== profile.id);
      const other = state.profiles.find((p) => p.id === otherID);
      if (other) parts.push(`clashes with ${other.name}`);
    }
    if (profile.id === settings.profileID) parts.push('this phone');
    return parts.join(' · ');
  };

  const endel = state.speaker.endel;

  return (
    <Screen title="Settings">
      {desk ? null : (
        <>
          <SectionLabel>Profiles</SectionLabel>
          <Panel>
            {state.profiles.map((profile, index) => (
              <LinkRow
                key={profile.id}
                title={profile.name}
                subtitle={subtitle(profile)}
                showsLine={index > 0}
                onPress={() => router.push({ pathname: '/profile/[id]', params: { id: profile.id } })}
              />
            ))}
            <LinkRow title="Add profile" trailing={<View />} onPress={() => router.push({ pathname: '/profile/[id]', params: { id: 'new' } })} />
          </Panel>
        </>
      )}

      <SectionLabel first={desk}>{isWeb ? 'Display' : 'This phone'}</SectionLabel>
      <Panel>
        <Dropdown
          title="Temperature scale"
          subtitle={isWeb ? 'Shown in this browser' : 'Shown on this phone'}
          valueText={unitNames[settings.unit]}
          selection={settings.unit}
          options={units.map((u) => ({ value: u, name: scaleNames[u] }))}
          onSelect={settings.setUnit}
          showsLine={false}
        />
      </Panel>

      <SectionLabel>The bed</SectionLabel>
      <Panel>
        <LinkRow
          title={state.hub.name}
          subtitle={hubLine}
          icon="server.rack"
          showsLine={false}
          href="/hub"
          trailing={
            <View style={styles.hubValue}>
              {admin.availableRelease ? (
                <View style={[styles.badge, { backgroundColor: colors.cool }, desk && { borderRadius: 6 }]}>
                  <T variant="caption" weight="bold" color="#FFFFFF">
                    Update
                  </T>
                </View>
              ) : null}
              <RowValue />
            </View>
          }
        />
        {/* A hub from before 2026-12-11 has no session settings or hand edits. */}
        {hasSessionEdits(state) ? <LinkRow title="Sleep sessions" subtitle="Nights, naps and fixing them" href="/sessions" /> : null}
        <LinkRow title="In-bed labels" subtitle="For testing how well the hub sees you" href="/labels" />
        {!isDemo ? <LinkRow title="Pair another phone" href="/pairing" /> : null}
        {/* Browsers refuse Eight Sleep's API (CORS), so the web build can't import. */}
        {!isDemo && !isWeb ? <LinkRow title="Eight Sleep history" href="/eight-sleep" /> : null}
        <Row
          title="Prime the water"
          subtitle={state.water.hasWater === false ? 'The tank is empty' : null}
          trailing={
            <Action title={state.water.isPriming ? 'Priming' : 'Start'} onPress={() => setConfirmingPrime(true)} disabled={!!state.water.isPriming || !canControl} />
          }
        />
        {isWeb ? null : (
          <View>
            <Hairline />
            <T color={colors.red} style={styles.destructive} onPress={() => setConfirmingLeave(true)} accessibilityRole="button">
              Leave this hub
            </T>
          </View>
        )}
      </Panel>

      {typeof endel === 'boolean' ? (
        <>
          <SectionLabel>Experimental</SectionLabel>
          <Panel>
            <ToggleRow
              title="Endel soundscapes"
              subtitle="Endel Sleep and Rainy Outside on the speaker. Unofficial, so it may stop working."
              showsLine={false}
              value={endel}
              onChange={(on) => send({ type: 'setEndel', enabled: on })}
            />
          </Panel>
        </>
      ) : null}

      {/* The web build holds no pairing: the container does. It signs out instead, at the end, apart from the bed's settings. */}
      {isWeb ? (
        <>
          <SectionLabel>This browser</SectionLabel>
          <Panel>
            <T color={colors.red} style={[styles.destructive, desk && styles.deskDestructive]} onPress={() => void hub.signOut()} accessibilityRole="button">
              Sign out
            </T>
          </Panel>
        </>
      ) : null}

      <Dialog
        visible={isConfirmingPrime}
        title="Prime the water?"
        message="The pumps run water through the bed's lines to push out air, for a few minutes. You'll hear them. Do it with no one in bed and the water tank full."
        onDismiss={() => setConfirmingPrime(false)}
        actions={[
          { title: 'Prime', onPress: () => send({ type: 'prime' }) },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
      <Dialog
        visible={isConfirmingLeave}
        title="Leave this hub?"
        message="The bed keeps running. This phone forgets it and has to pair again."
        onDismiss={() => setConfirmingLeave(false)}
        actions={[
          { title: 'Leave', destructive: true, onPress: () => void hub.unpair() },
          { title: 'Cancel', cancel: true, onPress: () => {} },
        ]}
      />
    </Screen>
  );
}

const styles = StyleSheet.create({
  destructive: { minHeight: 56, lineHeight: 56 },
  deskDestructive: { minHeight: 48, lineHeight: 48 },
  hubValue: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  badge: { paddingHorizontal: 8, paddingVertical: 3, borderRadius: 999 },
});
