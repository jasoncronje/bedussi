/**
 * The top bar of both tabs (ProfileToolbar.swift): the profile's name, which
 * opens the app's own profile menu (switch, edit, add), and the way into
 * settings.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { Profile } from '@bedussi/hub-client';
import { router } from 'expo-router';
import { useEffect, useState } from 'react';
import { Animated, Modal, Pressable, StyleSheet, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { formatLevel, zoneNames } from '@/design/format';
import { useTheme } from '@/design';

import { Glass } from './Glass';
import * as Haptics from './haptics';
import { sideState } from './model';
import { Hairline } from './Row';
import { BarKey } from './Screen';
import { useSettings } from './settings';
import { T } from './Text';
import { useBed } from './useBed';

export function ProfileToolbar() {
  const { colors, scheme } = useTheme();
  const { state, profile } = useBed();
  const insets = useSafeAreaInsets();
  const [isOpen, setOpen] = useState(false);
  const spin = useState(() => new Animated.Value(0))[0];
  const shown = useState(() => new Animated.Value(0))[0];

  useEffect(() => {
    Animated.timing(spin, { toValue: isOpen ? 1 : 0, duration: 250, useNativeDriver: true }).start();
    if (isOpen) Animated.spring(shown, { toValue: 1, useNativeDriver: true, speed: 22, bounciness: 2 }).start();
    else shown.setValue(0);
  }, [isOpen, spin, shown]);

  if (!state || !profile) return null;

  const close = () => setOpen(false);

  return (
    <View style={styles.bar}>
      <Pressable onPress={() => setOpen(!isOpen)} style={styles.name} accessibilityRole="button" accessibilityLabel={`Profile, ${profile.name}`} hitSlop={8}>
        <T variant="title2" weight="bold">
          {profile.name}
        </T>
        <Animated.View style={{ transform: [{ rotate: spin.interpolate({ inputRange: [0, 1], outputRange: ['0deg', '180deg'] }) }] }}>
          <Ionicons name="chevron-down" size={15} color={colors.dim} />
        </Animated.View>
      </Pressable>
      <View style={{ flex: 1 }} />
      <BarKey symbol="settings-outline" label="Settings" onPress={() => router.push('/settings')} />

      <Modal visible={isOpen} transparent animationType="fade" onRequestClose={close} statusBarTranslucent navigationBarTranslucent>
        <Pressable style={[StyleSheet.absoluteFill, { backgroundColor: 'rgba(0,0,0,0.18)' }]} onPress={close} accessibilityLabel="Close the profile menu" />
        <Animated.View
          style={[
            styles.menuWrap,
            {
              top: insets.top + 60,
              opacity: shown,
              transform: [{ scale: shown.interpolate({ inputRange: [0, 1], outputRange: [0.94, 1] }) }],
              transformOrigin: 'top left',
            },
          ]}
        >
          <Glass radius={16} style={[styles.menu, { backgroundColor: scheme === 'dark' ? 'rgb(40,40,44)' : 'rgb(250,250,252)' }]}>
            <ProfileMenuList onClose={close} />
          </Glass>
        </Animated.View>
      </Modal>
    </View>
  );
}

/**
 * The profile menu's rows: each profile (tap to show it here, pencil to
 * edit), then Add profile. Shared with the web's desktop profile switcher.
 */
export function ProfileMenuList({ onClose }: { onClose: () => void }) {
  const { colors } = useTheme();
  const { state, profile } = useBed();
  const settings = useSettings();
  if (!state || !profile) return null;
  const subtitle = (item: Profile) => {
    if (item.isPaused) return `${zoneNames[item.zone]} · paused`;
    const s = sideState(state, item.zone);
    return `${zoneNames[item.zone]} · ${s.isOn ? formatLevel(settings.unit, s.targetLevel ?? 0) : 'off'}`;
  };

  const close = onClose;
  return (
    <>
      {state.profiles.map((item, index) => {
        const isCurrent = item.id === profile.id;
        return (
          <View key={item.id}>
            {index > 0 && <Hairline />}
            <View style={styles.menuRow}>
              <Pressable
                style={styles.menuPick}
                onPress={() => {
                  if (!isCurrent) Haptics.selection();
                  settings.setProfileID(item.id);
                  close();
                }}
                accessibilityRole="button"
                accessibilityState={{ selected: isCurrent }}
              >
                <Ionicons name="checkmark" size={20} color={colors.cool} style={{ width: 20, opacity: isCurrent ? 1 : 0 }} />
                <View style={{ flex: 1, gap: 2 }}>
                  <T>{item.name}</T>
                  <T variant="subheadline" tone="dim">
                    {subtitle(item)}
                  </T>
                </View>
              </Pressable>
              <Pressable
                style={styles.pencil}
                onPress={() => {
                  close();
                  router.push({ pathname: '/profile/[id]', params: { id: item.id } });
                }}
                accessibilityRole="button"
                accessibilityLabel={`Edit ${item.name}`}
              >
                <Ionicons name="pencil" size={18} color={colors.dim} />
              </Pressable>
            </View>
          </View>
        );
      })}
      <Hairline />
      <Pressable
        style={styles.add}
        onPress={() => {
          close();
          router.push({ pathname: '/profile/[id]', params: { id: 'new' } });
        }}
        accessibilityRole="button"
      >
        <Ionicons name="add" size={22} color={colors.ink} style={{ width: 20 }} />
        <T>Add profile</T>
      </Pressable>
    </>
  );
}

const styles = StyleSheet.create({
  bar: { height: 60, flexDirection: 'row', alignItems: 'center', paddingLeft: 16 + 6, paddingRight: 16 },
  name: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  menuWrap: { position: 'absolute', left: 16, width: 300 },
  menu: { paddingLeft: 16, paddingRight: 6, paddingVertical: 4 },
  menuRow: { flexDirection: 'row', alignItems: 'center' },
  menuPick: { flex: 1, flexDirection: 'row', alignItems: 'center', gap: 12, minHeight: 60 },
  pencil: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  add: { flexDirection: 'row', alignItems: 'center', gap: 12, minHeight: 52 },
});
