/**
 * The sky behind every screen (Ground.swift + Sky.swift): the mood's four
 * colours, drifting. Drawn by Skia when the build has it; otherwise a still
 * gradient of the same colours (the iOS app's fallback without Metal).
 */

import type { ComponentType } from 'react';
import { StyleSheet, View } from 'react-native';

import { skyColors, toHex, useTheme, type Mood, type RGB } from '@/design';

import { native } from './native';

type Four = [RGB, RGB, RGB, RGB];
type SkyProps = { colors: Four; grain: number };

const Live: ComponentType<SkyProps> | null =
  // eslint-disable-next-line @typescript-eslint/no-require-imports -- loaded only when this build has the native module
  native.skia && native.reanimated ? (require('./SkySkia') as { default: ComponentType<SkyProps> }).default : null;

type GradientView = ComponentType<{ colors: string[]; style: object; start: object; end: object }>;
  // eslint-disable-next-line @typescript-eslint/no-require-imports -- loaded only when this build has the native module
const Gradient: GradientView | null = native.linearGradient ? (require('expo-linear-gradient') as { LinearGradient: GradientView }).LinearGradient : null;

export function Ground({ mood }: { mood: Mood }) {
  const { scheme, colors: palette } = useTheme();
  const colors = skyColors(mood, scheme) as Four;
  const grain = Math.min(Math.max(mood.strength, 0), 1) * (scheme === 'dark' ? 0.3 : 0.12);

  return (
    <View style={[StyleSheet.absoluteFill, { backgroundColor: palette.background }]} pointerEvents="none">
      {Live ? (
        <Live colors={colors} grain={grain} />
      ) : Gradient ? (
        <Gradient
          colors={[toHex(colors[1]), toHex(colors[0]), toHex(colors[3])]}
          start={{ x: 0, y: 0 }}
          end={{ x: 0.4, y: 1 }}
          style={StyleSheet.absoluteFill}
        />
      ) : (
        <View style={[StyleSheet.absoluteFill, { backgroundColor: toHex(colors[1]) }]} />
      )}
    </View>
  );
}

/** A linear gradient when the build has expo-linear-gradient; otherwise the last colour, flat. */
export function OptionalGradient({ colors, start, end, style }: { colors: string[]; start: { x: number; y: number }; end: { x: number; y: number }; style: object }) {
  if (Gradient) return <Gradient colors={colors} start={start} end={end} style={style} />;
  return <View style={[style, { backgroundColor: colors[colors.length - 1] }]} />;
}
