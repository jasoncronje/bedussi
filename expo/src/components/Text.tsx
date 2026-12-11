/** Text in the app's faces: the iOS text styles in Inter. */

import type { ReactNode } from 'react';
import { Text as RNText, type StyleProp, type TextProps, type TextStyle } from 'react-native';

import { useDesktopScale } from '@/desktop/useDesktop';
import { caps, text, useTheme, type TextStyleName, type Weight } from '@/design';

type Tone = 'ink' | 'dim' | 'faint' | 'cool' | 'warm' | 'night' | 'background';

export function T({
  children,
  style,
  variant = 'body',
  weight,
  tone = 'ink',
  color,
  ...rest
}: TextProps & {
  children?: ReactNode;
  style?: StyleProp<TextStyle>;
  variant?: TextStyleName;
  weight?: Weight;
  tone?: Tone;
  color?: string;
}) {
  const { colors } = useTheme();
  const desk = useDesktopScale();
  return (
    <RNText {...rest} style={[text(variant, weight, desk), { color: color ?? colors[tone] }, style]}>
      {children}
    </RNText>
  );
}

/** A small uppercase label above a value or a group of rows (Caps.swift). */
export function Caps({ children, style }: { children: ReactNode; style?: StyleProp<TextStyle> }) {
  const { colors } = useTheme();
  return <RNText style={[caps, { color: colors.dim }, style]}>{children}</RNText>;
}

/** Body text for a field, at the desktop layout's size when in it. */
export function useBodyText(): TextStyle {
  return text('body', undefined, useDesktopScale());
}
