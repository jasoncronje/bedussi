/** Every presence label on the hub, by night, each one removable (LabelsView.swift). */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { PresenceLabel, Side } from '@bedussi/hub-client';
import { useEffect, useState } from 'react';
import { RefreshControl, StyleSheet, View } from 'react-native';

import { Panel } from '@/components/Glass';
import { zoneSides } from '@/components/model';
import { Tap } from '@/components/Press';
import { Row } from '@/components/Row';
import { Screen } from '@/components/Screen';
import { LabelPanel } from '@/components/sleep/LabelPanel';
import { useLabels } from '@/components/sleep/useLabels';
import { Caps, T } from '@/components/Text';
import { useBed } from '@/components/useBed';
import { iconForSymbol, moods, useTheme } from '@/design';
import { clockText } from '@/design/format';

/** Labels grouped by the day their night ends: anything before noon belongs to the night before. */
function byNight(labels: PresenceLabel[]): { day: number; labels: PresenceLabel[] }[] {
  const groups = new Map<number, PresenceLabel[]>();
  for (const label of labels) {
    const d = new Date(label.atMs + 12 * 3600 * 1000);
    d.setHours(0, 0, 0, 0);
    const day = d.getTime();
    groups.set(day, [...(groups.get(day) ?? []), label]);
  }
  return [...groups.keys()].sort((a, b) => b - a).map((day) => ({ day, labels: groups.get(day) ?? [] }));
}

export default function LabelsScreen() {
  const { colors } = useTheme();
  const { state } = useBed();
  const store = useLabels();
  const [isRefreshing, setRefreshing] = useState(false);

  const { load } = store;
  useEffect(() => {
    void load();
  }, [load]);

  const sideName = (side: Side) => {
    const name = side === 'left' ? 'Left' : 'Right';
    const profile = state?.profiles.find((p) => zoneSides(p.zone).includes(side));
    return profile ? `${name} · ${profile.name}` : name;
  };

  return (
    <Screen
      title="In-bed labels"
      mood={moods.night}
      refreshControl={
        <RefreshControl
          refreshing={isRefreshing}
          tintColor={colors.dim}
          onRefresh={() => {
            setRefreshing(true);
            void load().finally(() => setRefreshing(false));
          }}
        />
      }
    >
      <View style={{ paddingTop: 8 }}>
        <LabelPanel linksToLabels={false} />
      </View>
      {store.labels.length === 0 ? (
        <T variant="subheadline" tone="dim" style={styles.empty}>
          No labels yet.
        </T>
      ) : (
        <View style={{ gap: 8 }}>
          {byNight(store.labels).map((night) => (
            <View key={night.day} style={{ gap: 8 }}>
              <Caps style={styles.day}>{new Date(night.day).toLocaleDateString(undefined, { weekday: 'long', day: 'numeric', month: 'short' })}</Caps>
              <Panel>
                {night.labels.map((label, index) => (
                  <Row
                    key={label.id}
                    title={label.state === 'in' ? 'In bed' : 'Out'}
                    subtitle={`${sideName(label.side)} · ${clockText(new Date(label.atMs))}`}
                    icon={label.state === 'in' ? 'bed.double.fill' : 'figure.walk'}
                    showsLine={index > 0}
                    trailing={
                      <Tap onPress={() => void store.remove(label)} accessibilityRole="button" accessibilityLabel="Remove" style={styles.trash}>
                        <Ionicons name={iconForSymbol('trash')} size={20} color={colors.ink} />
                      </Tap>
                    }
                  />
                ))}
              </Panel>
            </View>
          ))}
          <T variant="footnote" tone="dim" style={styles.footer}>
            The hub keeps labels until you remove them. They change nothing on the bed.
          </T>
        </View>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  empty: { textAlign: 'center', paddingTop: 40, paddingHorizontal: 24 },
  day: { paddingTop: 20, paddingLeft: 4 },
  trash: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  footer: { paddingTop: 16, paddingHorizontal: 4 },
});
