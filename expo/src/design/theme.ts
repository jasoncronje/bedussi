import { useColorScheme } from 'react-native';

import { palettes, type ColorScheme, type Palette } from './colors';

/** The palette for the system's current light or dark mode. */
export function useTheme(): { scheme: ColorScheme; colors: Palette } {
  const scheme: ColorScheme = useColorScheme() === 'dark' ? 'dark' : 'light';
  return { scheme, colors: palettes[scheme] };
}
