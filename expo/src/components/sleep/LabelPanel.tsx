/**
 * "In bed" and "Out" keys for each side, so the hub learns what presence
 * should have seen (LabelPanel.swift). A label changes nothing on the bed.
 * The last tap can be undone for a short while; older ones are removed on
 * the labels screen, which shows this panel at its top.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import type { PresenceLabel, Side } from '@bedussi/hub-client';
import { useIsFocused } from 'expo-router';
import { useEffect, useState } from 'react';
import { LayoutAnimation, StyleSheet, View } from 'react-native';

import { iconForSymbol, useTheme } from '@/design';
import { clockText } from '@/design/format';

import { Dialog } from '../Dialog';
import { Panel } from '../Glass';
import * as Haptics from '../haptics';
import { zoneSides } from '../model';
import { KeyPress } from '../Press';
import { Action, Hairline, SectionHeader } from '../Row';
import { Caps, T } from '../Text';
import { useBed } from '../useBed';
import { useNow } from '../useNow';

import { latestOn, useLabels } from './useLabels';

const undoMs = 20_000;

export function LabelPanel({ linksToLabels = true }: { /** False on the labels screen itself, where a link to it would go nowhere. */ linksToLabels?: boolean }) {
  const { colors } = useTheme();
  const { state } = useBed();
  const store = useLabels();
  const isFocused = useIsFocused();
  const now = useNow();
  /** The label just made, while it can still be undone. */
  const [undoable, setUndoable] = useState<PresenceLabel | null>(null);
  const [busy, setBusy] = useState<Side[]>([]);

  const { load } = store;
  useEffect(() => {
    // The labels screen loads them itself.
    if (linksToLabels) void load();
  }, [linksToLabels, load]);

  useEffect(() => {
    if (!undoable) return;
    const id = setTimeout(() => {
      LayoutAnimation.configureNext(LayoutAnimation.create(300, 'easeInEaseOut', 'opacity'));
      setUndoable(null);
    }, undoMs);
    return () => clearTimeout(id);
  }, [undoable]);

  const sideName = (side: Side) => {
    const name = side === 'left' ? 'Left' : 'Right';
    const profile = state?.profiles.find((p) => zoneSides(p.zone).includes(side));
    return profile ? `${name} · ${profile.name}` : name;
  };

  const add = async (side: Side, labelState: 'in' | 'out') => {
    setBusy((b) => [...b, side]);
    const label = await store.add(side, labelState);
    setBusy((b) => b.filter((s) => s !== side));
    if (label) {
      LayoutAnimation.configureNext(LayoutAnimation.create(300, 'easeInEaseOut', 'opacity'));
      setUndoable(label);
      Haptics.success();
    }
  };

  const column = (side: Side) => {
    // A label from an earlier night says nothing about tonight.
    const newest = latestOn(store.labels, side);
    const latest = newest && newest.atMs - now.getTime() > -16 * 3600 * 1000 ? newest : null;
    return (
      <View style={styles.column} accessibilityLabel={sideName(side)}>
        <T variant="subheadline" weight="semibold" numberOfLines={1}>
          {sideName(side)}
        </T>
        <T variant="footnote" tone="dim" numberOfLines={1} adjustsFontSizeToFit minimumFontScale={0.8} style={{ fontVariant: ['tabular-nums'] }}>
          {latest ? `${latest.state === 'in' ? 'In bed' : 'Out'} since ${clockText(new Date(latest.atMs))}` : 'No label tonight'}
        </T>
        <View style={styles.keys}>
          {(['in', 'out'] as const).map((labelState) => {
            const isCurrent = latest?.state === labelState;
            return (
              <View key={labelState} style={{ flex: 1 }}>
                <KeyPress
                  onPress={() => void add(side, labelState)}
                  disabled={busy.includes(side)}
                  radius={10}
                  accessibilityRole="button"
                  accessibilityLabel={`${side === 'left' ? 'Left' : 'Right'} ${labelState === 'in' ? 'in bed' : 'out of bed'}`}
                  accessibilityState={{ selected: isCurrent }}
                  style={[styles.key, { backgroundColor: isCurrent ? colors.ink : colors.key }]}
                >
                  <View style={styles.keySymbol}>
                    <Ionicons
                      name={iconForSymbol(labelState === 'in' ? 'bed.double.fill' : 'figure.walk')}
                      size={20}
                      color={isCurrent ? colors.background : colors.ink}
                    />
                  </View>
                  <T variant="footnote" weight="semibold" color={isCurrent ? colors.background : colors.ink}>
                    {labelState === 'in' ? 'In bed' : 'Out'}
                  </T>
                </KeyPress>
              </View>
            );
          })}
        </View>
      </View>
    );
  };

  return (
    <Panel>
      {linksToLabels ? (
        <SectionHeader title="Who's in bed" href="/labels" />
      ) : (
        <View style={styles.title} accessibilityRole="header">
          <Caps>Who&apos;s in bed</Caps>
        </View>
      )}
      <Hairline />
      <View style={styles.sides}>
        {column('left')}
        <View style={[styles.divider, { backgroundColor: colors.line }]} />
        {column('right')}
      </View>
      <Hairline />
      {undoable ? (
        <View style={styles.undo}>
          <Ionicons name={iconForSymbol('checkmark.circle.fill')} size={20} color={colors.dim} accessibilityElementsHidden importantForAccessibility="no" />
          <T variant="subheadline" numberOfLines={1} adjustsFontSizeToFit minimumFontScale={0.8} style={{ flex: 1, fontVariant: ['tabular-nums'] }}>
            {`${undoable.side === 'left' ? 'Left' : 'Right'} ${undoable.state === 'in' ? 'in bed' : 'out'} at ${clockText(new Date(undoable.atMs))}`}
          </T>
          <Action
            title="Undo"
            onPress={() => {
              const label = undoable;
              LayoutAnimation.configureNext(LayoutAnimation.create(300, 'easeInEaseOut', 'opacity'));
              setUndoable(null);
              void store.remove(label);
            }}
          />
        </View>
      ) : (
        <T variant="footnote" tone="dim" style={{ paddingVertical: 12 }}>
          Tap when you get in or out. It changes nothing on the bed; it checks how well the hub sees you.
        </T>
      )}
      <Dialog
        visible={isFocused && store.errorMessage !== null}
        title="That didn't work"
        message={store.errorMessage}
        onDismiss={store.dismissError}
        actions={[{ title: 'OK', cancel: true, onPress: () => {} }]}
      />
    </Panel>
  );
}

const styles = StyleSheet.create({
  title: { minHeight: 48, justifyContent: 'center' },
  sides: { flexDirection: 'row', alignItems: 'stretch', paddingVertical: 16 },
  divider: { width: 1, marginHorizontal: 14 },
  column: { flex: 1, gap: 4 },
  keys: { flexDirection: 'row', gap: 8, paddingTop: 10 },
  key: { minHeight: 64, borderRadius: 10, alignItems: 'center', justifyContent: 'center', gap: 6 },
  keySymbol: { height: 24, justifyContent: 'center' },
  undo: { flexDirection: 'row', alignItems: 'center', gap: 12, minHeight: 52 },
});
