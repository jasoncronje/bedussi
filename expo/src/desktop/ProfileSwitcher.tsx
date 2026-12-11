/**
 * The desktop Bed page's profile switcher: the shown profile's name and
 * side, which opens the same menu as the phone's profile toolbar (pick,
 * edit, add). The page shows one profile at a time.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import { useState } from 'react';
import { Pressable, StyleSheet, View } from 'react-native';

import { Glass } from '@/components/Glass';
import { ProfileMenuList } from '@/components/ProfileToolbar';
import { T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { useTheme } from '@/design';
import { zoneNames } from '@/design/format';

import { dtext } from './ui';

export function ProfileSwitcher() {
  const { colors, scheme } = useTheme();
  const { state, profile } = useBed();
  const [open, setOpen] = useState(false);
  if (!state || !profile) return null;
  const many = state.profiles.length > 1;
  return (
    <View style={styles.wrap}>
      <Pressable
        onPress={() => setOpen(!open)}
        style={styles.who}
        accessibilityRole="button"
        accessibilityLabel={`Profile, ${profile.name}`}
        accessibilityHint={many ? 'Shows another profile' : 'Edits or adds a profile'}
      >
        <T style={dtext(17, 'semibold', 22)}>{profile.name}</T>
        <T style={dtext(14, 'medium', 20)} tone="dim">
          {zoneNames[profile.zone]}
        </T>
        <Ionicons name={open ? 'chevron-up' : 'chevron-down'} size={14} color={colors.dim} />
      </Pressable>
      {open ? (
        <>
          {/* A click anywhere else closes the menu. */}
          <Pressable style={styles.away} onPress={() => setOpen(false)} accessibilityLabel="Close the profile menu" />
          <Glass radius={12} style={[styles.menu, { backgroundColor: scheme === 'dark' ? 'rgb(28,28,32)' : 'rgb(252,252,253)' }]}>
            <ProfileMenuList onClose={() => setOpen(false)} />
          </Glass>
        </>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { zIndex: 10, alignSelf: 'flex-start' },
  who: { flexDirection: 'row', alignItems: 'baseline', gap: 8, paddingVertical: 4 },
  away: { position: 'fixed' as 'absolute', top: 0, left: 0, right: 0, bottom: 0 },
  menu: { position: 'absolute', top: 36, left: -16, width: 320, paddingLeft: 16, paddingRight: 6, paddingVertical: 4 },
});
