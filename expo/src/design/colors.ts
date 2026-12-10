/**
 * The app's colours, ported from ios/Bedussi/Design/Theme.swift.
 *
 * Text and surfaces follow light and dark mode; blue is cooling, red-amber is
 * warming, violet is the night. The iOS app reads its neutrals from UIKit's
 * system colours, so their resolved sRGB values are written out here.
 */

export type ColorScheme = 'light' | 'dark';

export interface Palette {
  /** Color(.systemBackground). */
  background: string;
  /** Color(.label): primary text. */
  ink: string;
  /** Color.secondary (UIKit secondaryLabel): second lines, row values. */
  dim: string;
  /** Color.primary at 30%: chevrons, disabled words. */
  faint: string;
  /** Color.primary at 10%: hairlines between rows. */
  line: string;
  /** Color.primary at 10%: the fill behind an action word. */
  key: string;
  /** Cooling. */
  cool: string;
  /** Warming. */
  warm: string;
  /** The night's violet (sleep screens). */
  night: string;
  /** AccentColor from the asset catalog. */
  accent: string;
  /** Color.red (UIKit systemRed): destructive words, like Leave this hub. */
  red: string;
}

/** Theme.cool / warm / night are the same in both modes. */
const fixed = {
  cool: '#4580E0', // rgb(0.27, 0.5, 0.88)
  warm: '#E64D42', // rgb(0.9, 0.3, 0.26)
  night: '#6661C7', // rgb(0.4, 0.38, 0.78)
} as const;

export const palettes: Record<ColorScheme, Palette> = {
  light: {
    background: '#FFFFFF',
    ink: '#000000',
    dim: 'rgba(60, 60, 67, 0.6)',
    faint: 'rgba(0, 0, 0, 0.3)',
    line: 'rgba(0, 0, 0, 0.1)',
    key: 'rgba(0, 0, 0, 0.1)',
    ...fixed,
    accent: '#5D5CE6', // rgb(0.365, 0.361, 0.902)
    red: '#FF3B30',
  },
  dark: {
    background: '#000000',
    ink: '#FFFFFF',
    dim: 'rgba(235, 235, 245, 0.6)',
    faint: 'rgba(255, 255, 255, 0.3)',
    line: 'rgba(255, 255, 255, 0.1)',
    key: 'rgba(255, 255, 255, 0.1)',
    ...fixed,
    accent: '#8B8DFF', // rgb(0.545, 0.553, 1.0)
    red: '#FF453A',
  },
};

/** Theme.temperature: blue below zero, warm above, dim at zero. */
export function temperatureColor(level: number, palette: Palette): string {
  return level < 0 ? palette.cool : level > 0 ? palette.warm : palette.dim;
}
