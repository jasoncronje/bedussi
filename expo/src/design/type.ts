/**
 * The type scale. iOS uses SF Pro through Dynamic Type text styles; Inter
 * stands in for it here (SF Pro is licensed for Apple platforms only). Sizes
 * and line heights are the iOS defaults at the standard ("Large") text size.
 *
 * Android ignores fontWeight on a custom font, so each weight is its own
 * family; always go through `text()` or `numeral()` rather than setting
 * fontWeight.
 */

import type { TextStyle } from 'react-native';

export const fontFamilies = {
  light: 'Inter_300Light',
  regular: 'Inter_400Regular',
  medium: 'Inter_500Medium',
  semibold: 'Inter_600SemiBold',
  bold: 'Inter_700Bold',
} as const;

export type Weight = keyof typeof fontFamilies;

/** iOS text styles: size, line height and default weight. */
export const textStyles = {
  largeTitle: { fontSize: 34, lineHeight: 41, weight: 'regular' },
  title: { fontSize: 28, lineHeight: 34, weight: 'regular' },
  title2: { fontSize: 22, lineHeight: 28, weight: 'regular' },
  title3: { fontSize: 20, lineHeight: 25, weight: 'regular' },
  headline: { fontSize: 17, lineHeight: 22, weight: 'semibold' },
  body: { fontSize: 17, lineHeight: 22, weight: 'regular' },
  callout: { fontSize: 16, lineHeight: 21, weight: 'regular' },
  subheadline: { fontSize: 15, lineHeight: 20, weight: 'regular' },
  footnote: { fontSize: 13, lineHeight: 18, weight: 'regular' },
  caption: { fontSize: 12, lineHeight: 16, weight: 'regular' },
  caption2: { fontSize: 11, lineHeight: 13, weight: 'regular' },
} as const satisfies Record<string, { fontSize: number; lineHeight: number; weight: Weight }>;

export type TextStyleName = keyof typeof textStyles;

/**
 * The web's desktop layout reads at desktop sizes (the mockup's 14 pt rows,
 * 12 pt second lines), not the phone's Dynamic Type defaults.
 */
const deskTextStyles: Partial<Record<TextStyleName, { fontSize: number; lineHeight: number }>> = {
  title2: { fontSize: 20, lineHeight: 26 },
  title3: { fontSize: 17, lineHeight: 22 },
  headline: { fontSize: 15, lineHeight: 20 },
  body: { fontSize: 14, lineHeight: 20 },
  callout: { fontSize: 14, lineHeight: 20 },
  subheadline: { fontSize: 12, lineHeight: 16 },
  footnote: { fontSize: 12, lineHeight: 16 },
};

/** A text style, optionally in another weight: `text('body', 'semibold')`; `desk` for the desktop layout's size. */
export function text(style: TextStyleName, weight?: Weight, desk = false): TextStyle {
  const s = { ...textStyles[style], ...(desk ? deskTextStyles[style] : null) };
  return { fontFamily: fontFamilies[weight ?? s.weight], fontSize: s.fontSize, lineHeight: s.lineHeight };
}

/**
 * Font.numeral: fixed-width digits in one weight, the face for every number
 * that matters. Sizes used on iOS: 112, 88, 72, 64, 56, 44, 28.
 */
export function numeral(size: number, weight: Weight = 'medium'): TextStyle {
  return {
    fontFamily: fontFamilies[weight],
    fontSize: size,
    // Set a line height so a numeral inside `T` never inherits body's 22pt.
    lineHeight: Math.round(size * 1.2),
    fontVariant: ['tabular-nums'],
  };
}

/** Caps: the small uppercase label above a value or a group of rows. */
export const caps: TextStyle = {
  ...text('caption', 'bold'),
  letterSpacing: 1.2,
  textTransform: 'uppercase',
};
