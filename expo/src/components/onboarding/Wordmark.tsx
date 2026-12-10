/** The bedussi wordmark: Skia draws the SVG; a build without Skia writes the name. */

import type { ComponentType } from 'react';

import { numeral, useTheme } from '@/design';

import { native } from '../native';
import { T } from '../Text';

type Drawing = ComponentType<{ width: number; color: string }>;
// eslint-disable-next-line @typescript-eslint/no-require-imports -- loaded only when this build has the native module
const Drawn: Drawing | null = native.skia ? (require('./WordmarkSkia') as { default: Drawing }).default : null;

export function Wordmark({ width = 208 }: { width?: number }) {
  const { colors } = useTheme();
  if (Drawn) return <Drawn width={width} color={colors.ink} />;
  return <T style={[numeral(44, 'bold'), { letterSpacing: -1 }]}>bedussi</T>;
}
