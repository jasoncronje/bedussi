/**
 * The app's own controls: GlassKey, the switch, Segments, Dropdown and
 * CommitSlider. Drawn here rather than taken from Material, to match the
 * iOS app's.
 */

import Ionicons from '@expo/vector-icons/Ionicons';
import { useEffect, useMemo, useRef, useState } from 'react';
import { Animated, LayoutAnimation, PanResponder, Pressable, StyleSheet, View, type LayoutChangeEvent } from 'react-native';

import { useDesktopScale } from '@/desktop/useDesktop';
import { iconForSymbol, radii, sizes, useTheme } from '@/design';

import { Glass } from './Glass';
import * as Haptics from './haptics';
import { KeyPress, Tap } from './Press';
import { Hairline, Row } from './Row';
import { T } from './Text';

/** A round glass key holding one symbol: minus, plus, play (GlassKey.swift). */
export function GlassKey({
  symbol,
  label,
  size = sizes.glassKey,
  onPress,
  disabled,
}: {
  symbol: string;
  label: string;
  size?: number;
  onPress: () => void;
  disabled?: boolean;
}) {
  const { colors } = useTheme();
  return (
    <KeyPress onPress={onPress} disabled={disabled} accessibilityRole="button" accessibilityLabel={label} radius={radii.key}>
      <Glass radius={radii.key} style={{ width: size, height: size, alignItems: 'center', justifyContent: 'center' }}>
        <Ionicons name={iconForSymbol(symbol)} size={Math.round(size * sizes.glassKeySymbolRatio * 1.15)} color={colors.ink} />
      </Glass>
    </KeyPress>
  );
}

/** The switch, as iOS 26 draws it: a wide pill with a capsule knob. */
export function Toggle({ value, onChange, disabled, label }: { value: boolean; onChange: (on: boolean) => void; disabled?: boolean; label?: string }) {
  const { colors, scheme } = useTheme();
  const at = useState(() => new Animated.Value(value ? 1 : 0))[0];
  useEffect(() => {
    Animated.spring(at, { toValue: value ? 1 : 0, useNativeDriver: false, bounciness: 4, speed: 18 }).start();
  }, [value, at]);
  const off = scheme === 'dark' ? 'rgba(120, 120, 128, 0.36)' : 'rgba(120, 120, 128, 0.16)';
  return (
    <Pressable
      onPress={() => {
        Haptics.selection();
        onChange(!value);
      }}
      disabled={disabled}
      accessibilityRole="switch"
      accessibilityState={{ checked: value, disabled }}
      accessibilityLabel={label}
      hitSlop={8}
      style={{ opacity: disabled ? 0.4 : 1 }}
    >
      <Animated.View
        style={[styles.track, { backgroundColor: at.interpolate({ inputRange: [0, 1], outputRange: [off, colors.cool] }) }]}
      >
        <Animated.View
          style={[styles.knob, { transform: [{ translateX: at.interpolate({ inputRange: [0, 1], outputRange: [2, 64 - 37 - 2] }) }] }]}
        />
      </Animated.View>
    </Pressable>
  );
}

/** A titled row with a switch on the right. */
export function ToggleRow({
  title,
  subtitle,
  value,
  onChange,
  showsLine = true,
  disabled,
}: {
  title: string;
  subtitle?: string;
  value: boolean;
  onChange: (on: boolean) => void;
  showsLine?: boolean;
  disabled?: boolean;
}) {
  return <Row title={title} subtitle={subtitle} showsLine={showsLine} trailing={<Toggle value={value} onChange={onChange} disabled={disabled} label={title} />} />;
}

/** A row of words; the chosen one is ink and underlined (Segments.swift). */
export function Segments<V extends string | number>({
  options,
  selection,
  onSelect,
}: {
  options: { value: V; name: string }[];
  selection: V | null;
  onSelect: (value: V) => void;
}) {
  const { colors } = useTheme();
  return (
    <View style={styles.segments}>
      {options.map((option, index) => {
        const isOn = option.value === selection;
        return (
          <View key={String(option.value)} style={{ flexDirection: 'row', flexGrow: index < options.length - 1 ? 1 : 0 }}>
            <Pressable
              onPress={() => {
                if (!isOn) Haptics.selection();
                onSelect(option.value);
              }}
              accessibilityRole="button"
              accessibilityState={{ selected: isOn }}
              style={styles.segment}
            >
              <T variant="callout" weight={isOn ? 'semibold' : 'regular'} tone={isOn ? 'ink' : 'dim'}>
                {option.name}
              </T>
              <View style={[styles.underline, { backgroundColor: isOn ? colors.ink : 'transparent' }]} />
            </Pressable>
            {index < options.length - 1 ? <View style={{ flex: 1, minWidth: 8 }} /> : null}
          </View>
        );
      })}
    </View>
  );
}

/** Two or three choices in a pill, like the system segmented control. */
export function Picker<V extends string | number>({
  options,
  selection,
  onSelect,
}: {
  options: { value: V; name: string }[];
  selection: V;
  onSelect: (value: V) => void;
}) {
  const { scheme } = useTheme();
  return (
    <View style={[styles.picker, { backgroundColor: scheme === 'dark' ? 'rgba(118,118,128,0.24)' : 'rgba(118,118,128,0.12)' }]}>
      {options.map((option) => {
        const isOn = option.value === selection;
        return (
          <Pressable
            key={String(option.value)}
            onPress={() => {
              if (!isOn) Haptics.selection();
              onSelect(option.value);
            }}
            style={[styles.pickerItem, isOn && { backgroundColor: scheme === 'dark' ? 'rgba(255,255,255,0.22)' : '#FFFFFF', boxShadow: '0px 2px 6px rgba(0,0,0,0.12)' }]}
            accessibilityRole="button"
            accessibilityState={{ selected: isOn }}
          >
            <T variant="subheadline" weight={isOn ? 'semibold' : 'medium'}>
              {option.name}
            </T>
          </Pressable>
        );
      })}
    </View>
  );
}

/** A row that opens in place to a short list of choices (Dropdown.swift). */
export function Dropdown<V extends string | number>({
  title,
  selection,
  options,
  onSelect,
  showsLine = true,
  valueText,
  subtitle,
}: {
  title: string;
  selection: V;
  options: { value: V; name: string }[];
  onSelect: (value: V) => void;
  showsLine?: boolean;
  /** What the closed row shows, when it differs from the choice's name. */
  valueText?: string;
  subtitle?: string;
}) {
  const { colors } = useTheme();
  const desk = useDesktopScale();
  const [isOpen, setOpen] = useState(false);
  const spin = useState(() => new Animated.Value(0))[0];
  const toggle = (open: boolean) => {
    LayoutAnimation.configureNext(LayoutAnimation.create(250, 'easeInEaseOut', 'opacity'));
    Animated.timing(spin, { toValue: open ? 1 : 0, duration: 250, useNativeDriver: true }).start();
    setOpen(open);
  };
  const name = valueText ?? options.find((o) => o.value === selection)?.name ?? '';
  return (
    <View>
      <Tap onPress={() => toggle(!isOpen)} accessibilityRole="button" accessibilityValue={{ text: name }}>
        <Row
          title={title}
          subtitle={subtitle}
          showsLine={showsLine}
          trailing={
            <View style={{ flexDirection: 'row', alignItems: 'center', gap: 8 }}>
              <T tone="dim">{name}</T>
              <Animated.View style={{ transform: [{ rotate: spin.interpolate({ inputRange: [0, 1], outputRange: ['0deg', '180deg'] }) }] }}>
                <Ionicons name="chevron-down" size={15} color={colors.faint} />
              </Animated.View>
            </View>
          }
        />
      </Tap>
      {isOpen ? (
        <View style={[styles.choices, { backgroundColor: colors.key }]}>
          {options.map((option, index) => {
            const isOn = option.value === selection;
            return (
              <View key={String(option.value)}>
                {index > 0 && <Hairline />}
                <Pressable
                  onPress={() => {
                    if (!isOn) Haptics.selection();
                    onSelect(option.value);
                    toggle(false);
                  }}
                  style={[styles.choice, desk && { minHeight: 38 }]}
                  accessibilityRole="button"
                  accessibilityState={{ selected: isOn }}
                >
                  <T tone={isOn ? 'ink' : 'dim'} style={{ flex: 1 }}>
                    {option.name}
                  </T>
                  {isOn ? <Ionicons name="checkmark" size={desk ? 16 : 20} color={colors.cool} /> : null}
                </Pressable>
              </View>
            );
          })}
        </View>
      ) : null}
    </View>
  );
}

/** A slider sending its value once the finger lifts (CommitSlider.swift). */
export function CommitSlider({
  label,
  value,
  min,
  max,
  step = 1,
  onCommit,
  onChange,
  ticks,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  onCommit: (value: number) => void;
  /** Called while dragging, for a label that follows the finger. */
  onChange?: (value: number) => void;
  /** Dots under the track, like the system slider's ticks. */
  ticks?: number;
}) {
  const { colors, scheme } = useTheme();
  const [width, setWidth] = useState(0);
  const [local, setLocal] = useState<number | null>(null);
  const shown = local ?? value;
  // What the finger's handlers read; kept current after each render.
  const live = useRef({ width: 0, start: 0, value: 0, min, max, step, onCommit, onChange });
  useEffect(() => {
    Object.assign(live.current, { min, max, step, onCommit, onChange });
  });
  // A new value from outside replaces the one the finger left.
  const [seen, setSeen] = useState(value);
  if (seen !== value) {
    setSeen(value);
    setLocal(null);
  }

  const responder = useMemo(() => {
    const valueAt = (x: number) => {
      const { width: full, min: lo, max: hi, step: by } = live.current;
      const w = Math.max(full - thumbWidth, 1);
      const raw = lo + (Math.min(Math.max(x - thumbWidth / 2, 0), w) / w) * (hi - lo);
      return Math.min(Math.max(Math.round(raw / by) * by, lo), hi);
    };
    // The handlers read the ref on touch, never while rendering.
    // eslint-disable-next-line react-hooks/refs
    return PanResponder.create({
      onStartShouldSetPanResponder: () => true,
      onMoveShouldSetPanResponder: () => true,
      onPanResponderTerminationRequest: () => false,
      onPanResponderGrant: (e) => {
        live.current.start = e.nativeEvent.locationX;
        const v = valueAt(e.nativeEvent.locationX);
        live.current.value = v;
        setLocal(v);
        live.current.onChange?.(v);
      },
      onPanResponderMove: (_, g) => {
        const v = valueAt(live.current.start + g.dx);
        if (v !== live.current.value) {
          live.current.value = v;
          Haptics.selection();
          setLocal(v);
          live.current.onChange?.(v);
        }
      },
      onPanResponderRelease: () => live.current.onCommit(live.current.value),
      onPanResponderTerminate: () => live.current.onCommit(live.current.value),
    });
  }, []);

  const share = max > min ? (shown - min) / (max - min) : 0;
  const left = share * Math.max(width - thumbWidth, 0);
  const trackOff = scheme === 'dark' ? 'rgba(120,120,128,0.36)' : 'rgba(120,120,128,0.2)';

  return (
    <View
      onLayout={(e: LayoutChangeEvent) => {
        live.current.width = e.nativeEvent.layout.width;
        setWidth(e.nativeEvent.layout.width);
      }}
      style={styles.slider}
      accessibilityRole="adjustable"
      accessibilityLabel={label}
      accessibilityValue={{ min, max, now: shown }}
      {...responder.panHandlers}
    >
      <View pointerEvents="none" style={[styles.sliderTrack, { backgroundColor: trackOff }]}>
        <View style={{ width: left + thumbWidth / 2, height: '100%', backgroundColor: colors.cool, borderRadius: 3 }} />
      </View>
      {ticks ? (
        <View pointerEvents="none" style={[styles.ticks, { paddingHorizontal: thumbWidth / 2 }]}>
          {Array.from({ length: ticks }, (_, i) => (
            <View key={i} style={[styles.tick, { backgroundColor: colors.faint }]} />
          ))}
        </View>
      ) : null}
      <View pointerEvents="none" style={[styles.thumb, { left }]} />
    </View>
  );
}

const thumbWidth = 38;

const styles = StyleSheet.create({
  track: { width: 64, height: 28, borderRadius: 14, justifyContent: 'center' },
  knob: { width: 37, height: 24, borderRadius: 12, backgroundColor: '#FFFFFF', boxShadow: '0px 1px 3px rgba(0,0,0,0.18)' },
  segments: { flexDirection: 'row' },
  segment: { minHeight: 44, justifyContent: 'center' },
  underline: { position: 'absolute', left: 0, right: 0, bottom: 0, height: 2 },
  picker: { flexDirection: 'row', borderRadius: 100, padding: 3 },
  pickerItem: { flex: 1, minHeight: 34, borderRadius: 100, alignItems: 'center', justifyContent: 'center' },
  choices: { borderRadius: radii.card, marginBottom: 12 },
  choice: { minHeight: 48, paddingHorizontal: 14, flexDirection: 'row', alignItems: 'center' },
  slider: { height: 44, justifyContent: 'center' },
  sliderTrack: { height: 6, borderRadius: 3, overflow: 'hidden', marginHorizontal: 0 },
  ticks: { position: 'absolute', left: 0, right: 0, top: 31, flexDirection: 'row', justifyContent: 'space-between' },
  tick: { width: 3, height: 3, borderRadius: 1.5 },
  thumb: {
    position: 'absolute',
    top: 10,
    width: thumbWidth,
    height: 24,
    borderRadius: 12,
    backgroundColor: '#FFFFFF',
    boxShadow: '0px 2px 8px rgba(0,0,0,0.16)',
  },
});
