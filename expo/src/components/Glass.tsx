/**
 * Liquid Glass, as Android draws it: a translucent sheet with a lit rim and
 * a soft shadow, over the sky. The sky behind is a slow, blurred gradient,
 * so a live backdrop blur or refraction would look the same while costing a
 * full re-render of the screen every frame; the painted sheet does not.
 * (See the report on react-native-liquid-glassmorphism in the commit log.)
 */

import type { ReactNode } from 'react';
import { StyleSheet, View, type StyleProp, type ViewStyle } from 'react-native';

import { useDesktopScale } from '@/desktop/useDesktop';
import { radii, useTheme } from '@/design';

export interface GlassProps {
  children?: ReactNode;
  radius?: number;
  /** A colour laid over the glass, like `.glassEffect(.regular.tint(...))`. */
  tint?: string;
  style?: StyleProp<ViewStyle>;
  /** Drop the shadow, for glass that sits on other glass. */
  flat?: boolean;
}

export function useGlassColors() {
  const { scheme } = useTheme();
  return scheme === 'dark'
    ? {
        fill: 'rgba(255, 255, 255, 0.11)',
        rim: 'rgba(255, 255, 255, 0.16)',
        rimLow: 'rgba(255, 255, 255, 0.06)',
        shadow: '0px 10px 28px rgba(0, 0, 0, 0.35)',
      }
    : {
        fill: 'rgba(255, 255, 255, 0.62)',
        rim: 'rgba(255, 255, 255, 0.95)',
        rimLow: 'rgba(0, 0, 0, 0.09)',
        shadow: '0px 10px 28px rgba(30, 32, 48, 0.10)',
      };
}

export function Glass({ children, radius = radii.panel, tint, style, flat }: GlassProps) {
  const glass = useGlassColors();
  return (
    <View
      style={[
        {
          borderRadius: radius,
          backgroundColor: glass.fill,
          borderWidth: StyleSheet.hairlineWidth * 2,
          borderTopColor: glass.rim,
          borderLeftColor: glass.rimLow,
          borderRightColor: glass.rimLow,
          borderBottomColor: glass.rimLow,
          boxShadow: flat ? undefined : glass.shadow,
        },
        style,
      ]}
    >
      {tint ? <View pointerEvents="none" style={[StyleSheet.absoluteFill, { borderRadius: radius, backgroundColor: tint }]} /> : null}
      {children}
    </View>
  );
}

/** A sheet of glass that groups one feature's controls (Panel.swift). */
export function Panel({ children, style, tint }: { children?: ReactNode; style?: StyleProp<ViewStyle>; tint?: string }) {
  const desk = useDesktopScale();
  return (
    <Glass tint={tint} style={[{ paddingHorizontal: 20, paddingVertical: desk ? 4 : 8 }, style]}>
      {children}
    </Glass>
  );
}
