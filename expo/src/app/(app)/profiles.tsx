/**
 * Profiles: everyone the bed knows, which one this browser shows, and the
 * way to edit or add one. The desktop sidebar's Setup → Profiles; the phone
 * reaches the same through its profile menu and Settings.
 */

import type { Profile } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { View } from 'react-native';

import { Panel } from '@/components/Glass';
import { Action, LinkRow, Row } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { useSettings } from '@/components/settings';
import { T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { zoneNames } from '@/design/format';

export default function ProfilesScreen() {
  const { state, profile: shown } = useBed();
  const settings = useSettings();
  if (!state) return null;

  const subtitle = (profile: Profile) => {
    const parts = [zoneNames[profile.zone]];
    if (profile.isPaused) parts.push('paused');
    if (profile.isAway) parts.push('away');
    for (const conflict of state.profileConflicts) {
      if (!conflict.profileIds.includes(profile.id)) continue;
      const other = state.profiles.find((p) => p.id !== profile.id && conflict.profileIds.includes(p.id));
      if (other) parts.push(`clashes with ${other.name}`);
    }
    return parts.join(' · ');
  };

  return (
    <Screen title="Profiles">
      <Panel>
        {state.profiles.map((profile, index) => (
          <Row
            key={profile.id}
            title={profile.name}
            subtitle={subtitle(profile)}
            showsLine={index > 0}
            trailing={
              <View style={{ flexDirection: 'row', alignItems: 'center', gap: 8 }}>
                {profile.id === shown?.id ? (
                  <T variant="subheadline" tone="dim">
                    Shown here
                  </T>
                ) : (
                  <Action title="Show" onPress={() => settings.setProfileID(profile.id)} />
                )}
                <Action title="Edit" onPress={() => router.push({ pathname: '/profile/[id]', params: { id: profile.id } })} />
              </View>
            }
          />
        ))}
        <LinkRow title="Add profile" trailing={<View />} onPress={() => router.push({ pathname: '/profile/[id]', params: { id: 'new' } })} />
      </Panel>
      <T variant="footnote" tone="dim" style={{ paddingTop: 14, paddingHorizontal: 20 }}>
        A profile is a name, a side of the bed and its own night. Two profiles can&apos;t run on the same side at once.
      </T>
    </Screen>
  );
}
