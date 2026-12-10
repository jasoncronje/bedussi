/**
 * Shown where a profile can't run because another active profile has its
 * side (SideClaimCard.swift). Says who, and offers the way out: pause the
 * other one.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { HubState, Profile } from '@bedussi/hub-client';
import { useState } from 'react';
import { ActivityIndicator, StyleSheet, View } from 'react-native';

import { radii, useTheme } from '@/design';
import { namesList, zonePhrase } from '@/design/format';

import { Glass } from '../Glass';
import { Tap } from '../Press';
import { Action } from '../Row';
import { blockers, conflictingProfile, sharedZone } from '../model';
import { T } from '../Text';
import { useBed } from '../useBed';

export function SideClaimCard({
  title,
  message,
  error,
  primary,
  secondary,
  isWorking,
  onPrimary,
  onSecondary,
}: {
  title: string;
  message: string;
  error?: string | null;
  primary: string;
  secondary?: string;
  isWorking?: boolean;
  onPrimary: () => void;
  onSecondary?: () => void;
}) {
  const { colors } = useTheme();
  return (
    <Glass tint="rgba(102, 97, 199, 0.12)" style={styles.card}>
      <View style={styles.top}>
        <Ionicons name="people" size={15} color={colors.night} style={{ marginTop: 3 }} />
        <View style={{ flex: 1, gap: 4 }}>
          <T weight="semibold">{title}</T>
          <T variant="subheadline" tone="dim">
            {message}
          </T>
          {error ? (
            <T variant="subheadline" weight="medium" tone="warm" style={{ paddingTop: 4 }}>
              {error}
            </T>
          ) : null}
        </View>
      </View>
      <View style={styles.buttons}>
        <Tap onPress={onPrimary} disabled={isWorking} pressedOpacity={0.7} style={styles.hit} accessibilityRole="button" accessibilityLabel={primary}>
          <View style={[styles.claim, { backgroundColor: colors.night, opacity: isWorking ? 0.5 : 1 }]}>
            {isWorking ? <ActivityIndicator size="small" color="#FFFFFF" /> : null}
            <T variant="subheadline" weight="semibold" color="#FFFFFF" numberOfLines={1}>
              {primary}
            </T>
          </View>
        </Tap>
        {secondary && onSecondary ? <Action title={secondary} onPress={onSecondary} disabled={isWorking} /> : null}
      </View>
    </Glass>
  );
}

/** On the Bed screen: turning a paused profile back on, and a clash the hub already holds. */
export function ProfileClaimSection({ state, profile }: { state: HubState; profile: Profile }) {
  const { claim, isOffline } = useBed();
  const [isWorking, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [seenID, setSeenID] = useState(profile.id);
  if (seenID !== profile.id) {
    setSeenID(profile.id);
    setError(null);
  }

  const run = (work: () => Promise<string | null>) => {
    setWorking(true);
    setError(null);
    void work().then((e) => {
      setError(e);
      setWorking(false);
    });
  };
  const turnOn = (others: Profile[]) => run(() => claim({ ...profile, isPaused: false }, others));
  const pause = (who: Profile) => run(() => claim({ ...who, isPaused: true }, []));

  if (profile.isPaused) {
    const others = blockers(state, profile);
    const names = namesList(others.map((p) => p.name));
    if (others.length === 0) {
      return (
        <SideClaimCard
          title={`${profile.name} is paused`}
          message={`The bed does nothing for ${profile.name} until you turn it back on.`}
          error={error}
          primary="Turn on"
          isWorking={isWorking || isOffline}
          onPrimary={() => turnOn([])}
        />
      );
    }
    const place = zonePhrase(others.length === 1 ? sharedZone(profile, others[0]!) : 'both');
    return (
      <SideClaimCard
        title={`${profile.name} is paused`}
        message={`${names} ${others.length === 1 ? 'has' : 'have'} ${place}. Turning ${profile.name} on pauses ${names}; their settings stay as they are.`}
        error={error}
        primary={`Pause ${names} and turn on`}
        isWorking={isWorking || isOffline}
        onPrimary={() => turnOn(others)}
      />
    );
  }

  const other = conflictingProfile(state, profile);
  if (!other) return null;
  return (
    <SideClaimCard
      title={`${other.name} also runs on ${zonePhrase(sharedZone(profile, other))}`}
      message="Two profiles set the same side, so whichever changes last wins. Pause one of them."
      error={error}
      primary={`Pause ${other.name}`}
      secondary={`Pause ${profile.name}`}
      isWorking={isWorking || isOffline}
      onPrimary={() => pause(other)}
      onSecondary={() => pause(profile)}
    />
  );
}

const styles = StyleSheet.create({
  card: { paddingHorizontal: 16, paddingVertical: 4 },
  top: { flexDirection: 'row', gap: 10, paddingVertical: 14 },
  buttons: { flexDirection: 'row', flexWrap: 'wrap', gap: 8, paddingLeft: 26, paddingBottom: 8 },
  hit: { minHeight: 44, justifyContent: 'center' },
  claim: { minHeight: 34, paddingHorizontal: 14, borderRadius: radii.action, flexDirection: 'row', alignItems: 'center', gap: 6 },
});
