/** A bed with no profiles yet (MainView.swift, the empty case). */

import { router } from 'expo-router';
import { StyleSheet, View } from 'react-native';

import { moods } from '@/design';

import { Action } from './Row';
import { Ground } from './Sky';
import { T } from './Text';

export function NoProfile() {
  return (
    <View style={styles.fill}>
      <Ground mood={moods.cool} />
      <T variant="title2" weight="semibold">
        Who sleeps here?
      </T>
      <T tone="dim">A profile is a name and a side of the bed.</T>
      <Action title="Add profile" onPress={() => router.push({ pathname: '/profile/[id]', params: { id: 'new' } })} />
    </View>
  );
}

const styles = StyleSheet.create({
  fill: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: 16, padding: 32 },
});
