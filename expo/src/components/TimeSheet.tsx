/** A sheet with one time wheel (TimeSheet.swift). */

import { useEffect, useMemo, useRef, useState, type ComponentRef } from 'react';
import { ScrollView, StyleSheet, View, type NativeScrollEvent, type NativeSyntheticEvent } from 'react-native';

import { useDesktopScale } from '@/desktop/useDesktop';
import { useTheme } from '@/design';

import * as Haptics from './haptics';
import { Sheet } from './Sheet';
import { T } from './Text';

const itemHeight = 36;
const visibleRows = 5;

/** Whether this phone writes times with AM and PM. */
export function uses12Hour(): boolean {
  return /[AaPp]\.?\s?[Mm]/.test(new Date(2000, 0, 1, 15).toLocaleTimeString([], { hour: 'numeric' }));
}

function Wheel({ items, index, onChange, width }: { items: string[]; index: number; onChange: (index: number) => void; width: number }) {
  const ref = useRef<ComponentRef<typeof ScrollView>>(null);
  const last = useRef(index);
  useEffect(() => {
    const t = setTimeout(() => ref.current?.scrollTo({ y: index * itemHeight, animated: false }), 0);
    return () => clearTimeout(t);
    // Only on open: the wheel owns its position after that.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const settle = (e: NativeSyntheticEvent<NativeScrollEvent>) => {
    const i = Math.min(Math.max(Math.round(e.nativeEvent.contentOffset.y / itemHeight), 0), items.length - 1);
    if (i !== last.current) {
      last.current = i;
      onChange(i);
    }
  };
  const onScroll = (e: NativeSyntheticEvent<NativeScrollEvent>) => {
    const i = Math.round(e.nativeEvent.contentOffset.y / itemHeight);
    if (i !== last.current && i >= 0 && i < items.length) {
      Haptics.selection();
      last.current = i;
      onChange(i);
    }
  };
  return (
    <ScrollView
      ref={ref}
      style={{ width, height: itemHeight * visibleRows }}
      contentContainerStyle={{ paddingVertical: itemHeight * 2 }}
      snapToInterval={itemHeight}
      decelerationRate="fast"
      showsVerticalScrollIndicator={false}
      onScroll={onScroll}
      scrollEventThrottle={32}
      onMomentumScrollEnd={settle}
      onScrollEndDrag={settle}
      nestedScrollEnabled
    >
      {items.map((item, i) => (
        <View key={item + i} style={styles.item}>
          <T variant="title3" tone={i === index ? 'ink' : 'dim'} style={{ fontVariant: ['tabular-nums'] }}>
            {item}
          </T>
        </View>
      ))}
    </ScrollView>
  );
}

/** Hour and minute wheels, in 12- or 24-hour time as the phone writes it. */
export function TimeWheel({ minutes, onChange }: { minutes: number; onChange: (minutes: number) => void }) {
  const { colors } = useTheme();
  const twelve = useMemo(() => uses12Hour(), []);
  const hour = Math.floor(minutes / 60);
  const minute = minutes % 60;
  const hours = twelve ? Array.from({ length: 12 }, (_, i) => String(i === 0 ? 12 : i)) : Array.from({ length: 24 }, (_, i) => String(i).padStart(2, '0'));
  const mins = Array.from({ length: 60 }, (_, i) => String(i).padStart(2, '0'));
  const hourIndex = twelve ? hour % 12 : hour;
  const pm = hour >= 12;
  // The desktop layout: the wheels keep to their own width in the page's column, not across it.
  const desk = useDesktopScale();
  const set = (h: number, m: number) => onChange(((h % 24) + 24) % 24 * 60 + m);
  return (
    <View style={[styles.wheels, desk && styles.deskWheels]}>
      <View pointerEvents="none" style={[styles.band, { backgroundColor: colors.key }]} />
      <Wheel width={64} items={hours} index={hourIndex} onChange={(i) => set(twelve ? i + (pm ? 12 : 0) : i, minute)} />
      <Wheel width={64} items={mins} index={minute} onChange={(i) => set(hour, i)} />
      {twelve ? <Wheel width={64} items={['AM', 'PM']} index={pm ? 1 : 0} onChange={(i) => set((hour % 12) + (i === 1 ? 12 : 0), minute)} /> : null}
    </View>
  );
}

export function TimeSheet({
  visible,
  title,
  minutes,
  onDone,
  onCancel,
}: {
  visible: boolean;
  title: string;
  minutes: number;
  onDone: (minutes: number) => void;
  onCancel: () => void;
}) {
  const [value, setValue] = useState(minutes);
  // Each time it opens, it starts from the saved time.
  const [opened, setOpened] = useState({ visible, minutes });
  if (opened.visible !== visible || opened.minutes !== minutes) {
    setOpened({ visible, minutes });
    if (visible) setValue(minutes);
  }
  return (
    <Sheet visible={visible} title={title} onCancel={onCancel} confirm={{ title: 'Done', onPress: () => onDone(value) }} height={340} scroll={false}>
      {visible ? <TimeWheel minutes={value} onChange={setValue} /> : null}
    </Sheet>
  );
}

const styles = StyleSheet.create({
  wheels: { flexDirection: 'row', justifyContent: 'center', alignItems: 'center', gap: 8, marginTop: 20 },
  deskWheels: { width: 300, alignSelf: 'center' },
  band: { position: 'absolute', left: 8, right: 8, height: itemHeight, top: itemHeight * 2, borderRadius: 10 },
  item: { height: itemHeight, alignItems: 'center', justifyContent: 'center' },
});
